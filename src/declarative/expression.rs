// Expression evaluator for declarative workflows.
//
// Expressions use the syntax ${...} to reference workflow input, step outputs,
// and loop context variables.
//
// Supported expression patterns:
//   ${input}                    - Entire workflow input
//   ${input.field}              - Field from workflow input
//   ${input.nested.field}       - Nested field access
//   ${input.array[0]}           - Array index access
//   ${steps.stepName.output}    - Output from a previous step
//   ${loop.item}                - Current loop iteration item
//   ${loop.index}               - Current loop iteration index

use crate::error::{DuradxError, Result};
use serde_json::Value;
use std::collections::HashMap;

// ---------------------------------------------------------------------------
// Context Types
// ---------------------------------------------------------------------------

/// Context for expression evaluation.
#[derive(Debug, Clone)]
pub struct ExpressionContext {
    /// Workflow input.
    pub input: Value,
    /// Step outputs keyed by step name.
    pub steps: HashMap<String, Value>,
    /// Current loop context (if inside a loop).
    pub loop_ctx: Option<LoopContext>,
}

impl ExpressionContext {
    /// Create a new expression context with just the workflow input.
    pub fn new(input: Value) -> Self {
        Self {
            input,
            steps: HashMap::new(),
            loop_ctx: None,
        }
    }

    /// Add a step output to the context.
    pub fn set_step_output(&mut self, step_name: &str, output: Value) {
        self.steps.insert(step_name.to_string(), output);
    }

    /// Set the loop context for iteration.
    pub fn set_loop_context(&mut self, item: Value, index: usize) {
        self.loop_ctx = Some(LoopContext { item, index });
    }

    /// Clear the loop context.
    pub fn clear_loop_context(&mut self) {
        self.loop_ctx = None;
    }
}

/// Loop iteration context.
#[derive(Debug, Clone)]
pub struct LoopContext {
    /// Current iteration item.
    pub item: Value,
    /// Current iteration index (0-based).
    pub index: usize,
}

// ---------------------------------------------------------------------------
// Expression Evaluator
// ---------------------------------------------------------------------------

/// Expression evaluator for declarative workflows.
pub struct ExpressionEvaluator;

impl ExpressionEvaluator {
    /// Evaluate all expressions in a string, replacing ${...} patterns.
    ///
    /// If the entire string is a single expression (e.g., "${input.field}"),
    /// returns the actual JSON value. Otherwise, returns a string with
    /// interpolated values.
    pub fn evaluate_string(template: &str, ctx: &ExpressionContext) -> Result<Value> {
        let trimmed = template.trim();

        // Check if the entire string is a single expression
        if trimmed.starts_with("${") && trimmed.ends_with('}') {
            // Count braces to ensure it's a single expression
            let inner = &trimmed[2..trimmed.len() - 1];
            if !inner.contains("${") {
                // Single expression - return the actual value
                return Self::evaluate_expr(inner, ctx);
            }
        }

        // Multiple expressions or mixed content - interpolate as string
        let mut result = template.to_string();
        let mut start = 0;

        while let Some(expr_start) = result[start..].find("${") {
            let abs_start = start + expr_start;
            if let Some(expr_end) = result[abs_start..].find('}') {
                let abs_end = abs_start + expr_end;
                let expr = &result[abs_start + 2..abs_end];
                let value = Self::evaluate_expr(expr, ctx)?;
                let replacement = Self::value_to_string(&value);
                result.replace_range(abs_start..abs_end + 1, &replacement);
                start = abs_start + replacement.len();
            } else {
                // Unclosed expression
                return Err(DuradxError::ExpressionError(format!(
                    "unclosed expression starting at position {abs_start}"
                )));
            }
        }

        Ok(Value::String(result))
    }

    /// Evaluate a single expression and return the JSON value.
    pub fn evaluate_expr(expr: &str, ctx: &ExpressionContext) -> Result<Value> {
        let expr = expr.trim();

        // Handle comparison expressions for conditions
        if let Some(result) = Self::try_evaluate_comparison(expr, ctx)? {
            return Ok(result);
        }

        // Parse the expression path
        let parts = Self::parse_path(expr)?;
        if parts.is_empty() {
            return Err(DuradxError::ExpressionError(
                "empty expression".to_string(),
            ));
        }

        // Resolve the root variable
        let root = &parts[0];
        let value = match root.as_str() {
            "input" => ctx.input.clone(),
            "steps" => {
                if parts.len() < 2 {
                    return Err(DuradxError::ExpressionError(
                        "steps requires step name: steps.stepName".to_string(),
                    ));
                }
                let step_name = &parts[1];
                ctx.steps.get(step_name).cloned().unwrap_or(Value::Null)
            }
            "loop" => {
                let loop_ctx = ctx.loop_ctx.as_ref().ok_or_else(|| {
                    DuradxError::ExpressionError("loop context not available".to_string())
                })?;
                if parts.len() < 2 {
                    return Err(DuradxError::ExpressionError(
                        "loop requires property: loop.item or loop.index".to_string(),
                    ));
                }
                match parts[1].as_str() {
                    "item" => loop_ctx.item.clone(),
                    "index" => Value::Number(loop_ctx.index.into()),
                    other => {
                        return Err(DuradxError::ExpressionError(format!(
                            "unknown loop property: {other}"
                        )))
                    }
                }
            }
            other => {
                return Err(DuradxError::ExpressionError(format!(
                    "unknown root variable: {other}"
                )))
            }
        };

        // Navigate the remaining path
        let start_index = match root.as_str() {
            "steps" => 2, // skip "steps", step_name
            "loop" => 2,  // skip "loop", "item"/"index"
            _ => 1,       // skip "input"
        };

        Self::navigate_path(value, &parts[start_index..])
    }

    /// Recursively evaluate all expressions in a JSON value.
    pub fn evaluate_value(value: &Value, ctx: &ExpressionContext) -> Result<Value> {
        match value {
            Value::String(s) => {
                if s.contains("${") {
                    Self::evaluate_string(s, ctx)
                } else {
                    Ok(value.clone())
                }
            }
            Value::Array(arr) => {
                let evaluated: Result<Vec<Value>> =
                    arr.iter().map(|v| Self::evaluate_value(v, ctx)).collect();
                Ok(Value::Array(evaluated?))
            }
            Value::Object(obj) => {
                let mut result = serde_json::Map::new();
                for (k, v) in obj {
                    let key = if k.contains("${") {
                        match Self::evaluate_string(k, ctx)? {
                            Value::String(s) => s,
                            other => other.to_string(),
                        }
                    } else {
                        k.clone()
                    };
                    result.insert(key, Self::evaluate_value(v, ctx)?);
                }
                Ok(Value::Object(result))
            }
            _ => Ok(value.clone()),
        }
    }

    /// Parse a path expression into parts.
    /// Handles dot notation and array indexing.
    fn parse_path(expr: &str) -> Result<Vec<String>> {
        let mut parts = Vec::new();
        let mut current = String::new();
        let mut chars = expr.chars().peekable();

        while let Some(c) = chars.next() {
            match c {
                '.' => {
                    if !current.is_empty() {
                        parts.push(current.clone());
                        current.clear();
                    }
                }
                '[' => {
                    if !current.is_empty() {
                        parts.push(current.clone());
                        current.clear();
                    }
                    // Read array index
                    let mut index = String::new();
                    for c in chars.by_ref() {
                        if c == ']' {
                            break;
                        }
                        index.push(c);
                    }
                    // Store index as a special marker
                    parts.push(format!("[{index}]"));
                }
                _ => {
                    current.push(c);
                }
            }
        }

        if !current.is_empty() {
            parts.push(current);
        }

        Ok(parts)
    }

    /// Navigate a JSON value using path parts.
    fn navigate_path(mut value: Value, parts: &[String]) -> Result<Value> {
        for part in parts {
            if part.starts_with('[') && part.ends_with(']') {
                // Array index
                let index_str = &part[1..part.len() - 1];
                let index: usize = index_str.parse().map_err(|_| {
                    DuradxError::ExpressionError(format!("invalid array index: {index_str}"))
                })?;
                value = match value {
                    Value::Array(arr) => arr.get(index).cloned().unwrap_or(Value::Null),
                    _ => Value::Null,
                };
            } else {
                // Object field
                value = match value {
                    Value::Object(obj) => obj.get(part).cloned().unwrap_or(Value::Null),
                    _ => Value::Null,
                };
            }
        }
        Ok(value)
    }

    /// Try to evaluate a comparison expression.
    /// Returns Some(Value::Bool) if it's a comparison, None otherwise.
    fn try_evaluate_comparison(expr: &str, ctx: &ExpressionContext) -> Result<Option<Value>> {
        // Check for comparison operators
        let operators = ["==", "!=", ">=", "<=", ">", "<"];

        for op in operators {
            if let Some(pos) = expr.find(op) {
                let left_str = expr[..pos].trim();
                let right_str = expr[pos + op.len()..].trim();

                let left = Self::evaluate_operand(left_str, ctx)?;
                let right = Self::evaluate_operand(right_str, ctx)?;

                let result = match op {
                    "==" => Self::values_equal(&left, &right),
                    "!=" => !Self::values_equal(&left, &right),
                    ">" => Self::compare_values(&left, &right) == Some(std::cmp::Ordering::Greater),
                    "<" => Self::compare_values(&left, &right) == Some(std::cmp::Ordering::Less),
                    ">=" => matches!(
                        Self::compare_values(&left, &right),
                        Some(std::cmp::Ordering::Greater | std::cmp::Ordering::Equal)
                    ),
                    "<=" => matches!(
                        Self::compare_values(&left, &right),
                        Some(std::cmp::Ordering::Less | std::cmp::Ordering::Equal)
                    ),
                    _ => false,
                };

                return Ok(Some(Value::Bool(result)));
            }
        }

        Ok(None)
    }

    /// Evaluate a comparison operand (either an expression or a literal).
    fn evaluate_operand(operand: &str, ctx: &ExpressionContext) -> Result<Value> {
        let operand = operand.trim();

        // Check if it's an expression reference with ${} wrapper
        if operand.starts_with("${") && operand.ends_with('}') {
            let expr = &operand[2..operand.len() - 1];
            return Self::evaluate_expr(expr, ctx);
        }

        // Check if it's a string literal
        if (operand.starts_with('"') && operand.ends_with('"'))
            || (operand.starts_with('\'') && operand.ends_with('\''))
        {
            return Ok(Value::String(operand[1..operand.len() - 1].to_string()));
        }

        // Check if it's a number
        if let Ok(n) = operand.parse::<i64>() {
            return Ok(Value::Number(n.into()));
        }
        if let Ok(n) = operand.parse::<f64>() {
            return Ok(serde_json::Number::from_f64(n)
                .map(Value::Number)
                .unwrap_or(Value::Null));
        }

        // Check if it looks like a path expression (e.g., input.name, steps.step1.output)
        if operand.contains('.') || operand.starts_with("input") || operand.starts_with("steps") || operand.starts_with("loop") {
            return Self::evaluate_expr(operand, ctx);
        }

        // Check if it's a boolean
        if operand == "true" {
            return Ok(Value::Bool(true));
        }
        if operand == "false" {
            return Ok(Value::Bool(false));
        }

        // Check if it's null
        if operand == "null" {
            return Ok(Value::Null);
        }

        // Try to evaluate as an expression path
        Self::evaluate_expr(operand, ctx)
    }

    /// Check if two JSON values are equal.
    fn values_equal(left: &Value, right: &Value) -> bool {
        match (left, right) {
            (Value::Number(l), Value::Number(r)) => {
                l.as_f64().unwrap_or(0.0) == r.as_f64().unwrap_or(0.0)
            }
            _ => left == right,
        }
    }

    /// Compare two JSON values.
    fn compare_values(left: &Value, right: &Value) -> Option<std::cmp::Ordering> {
        match (left, right) {
            (Value::Number(l), Value::Number(r)) => {
                l.as_f64().partial_cmp(&r.as_f64())
            }
            (Value::String(l), Value::String(r)) => Some(l.cmp(r)),
            _ => None,
        }
    }

    /// Convert a JSON value to a string for interpolation.
    fn value_to_string(value: &Value) -> String {
        match value {
            Value::String(s) => s.clone(),
            Value::Null => "null".to_string(),
            Value::Bool(b) => b.to_string(),
            Value::Number(n) => n.to_string(),
            Value::Array(_) | Value::Object(_) => value.to_string(),
        }
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn make_context() -> ExpressionContext {
        let mut ctx = ExpressionContext::new(json!({
            "name": "test",
            "count": 42,
            "items": ["a", "b", "c"],
            "nested": {
                "value": "deep"
            }
        }));
        ctx.set_step_output(
            "step1",
            json!({
                "output": {
                    "result": "success",
                    "data": [1, 2, 3]
                }
            }),
        );
        ctx
    }

    #[test]
    fn test_evaluate_input() {
        let ctx = make_context();
        let result = ExpressionEvaluator::evaluate_string("${input}", &ctx).unwrap();
        assert!(result.is_object());
        assert_eq!(result["name"], "test");
    }

    #[test]
    fn test_evaluate_input_field() {
        let ctx = make_context();
        let result = ExpressionEvaluator::evaluate_string("${input.name}", &ctx).unwrap();
        assert_eq!(result, Value::String("test".to_string()));
    }

    #[test]
    fn test_evaluate_nested_field() {
        let ctx = make_context();
        let result = ExpressionEvaluator::evaluate_string("${input.nested.value}", &ctx).unwrap();
        assert_eq!(result, Value::String("deep".to_string()));
    }

    #[test]
    fn test_evaluate_array_index() {
        let ctx = make_context();
        let result = ExpressionEvaluator::evaluate_string("${input.items[1]}", &ctx).unwrap();
        assert_eq!(result, Value::String("b".to_string()));
    }

    #[test]
    fn test_evaluate_step_output() {
        let ctx = make_context();
        let result =
            ExpressionEvaluator::evaluate_string("${steps.step1.output.result}", &ctx).unwrap();
        assert_eq!(result, Value::String("success".to_string()));
    }

    #[test]
    fn test_evaluate_step_output_array() {
        let ctx = make_context();
        let result =
            ExpressionEvaluator::evaluate_string("${steps.step1.output.data[0]}", &ctx).unwrap();
        assert_eq!(result, json!(1));
    }

    #[test]
    fn test_evaluate_loop_context() {
        let mut ctx = make_context();
        ctx.set_loop_context(json!({"id": 123}), 2);

        let result = ExpressionEvaluator::evaluate_string("${loop.item.id}", &ctx).unwrap();
        assert_eq!(result, json!(123));

        let result = ExpressionEvaluator::evaluate_string("${loop.index}", &ctx).unwrap();
        assert_eq!(result, json!(2));
    }

    #[test]
    fn test_string_interpolation() {
        let ctx = make_context();
        let result = ExpressionEvaluator::evaluate_string(
            "Hello ${input.name}, you have ${input.count} items",
            &ctx,
        )
        .unwrap();
        assert_eq!(
            result,
            Value::String("Hello test, you have 42 items".to_string())
        );
    }

    #[test]
    fn test_evaluate_comparison_equal() {
        let ctx = make_context();
        let result =
            ExpressionEvaluator::evaluate_string("${input.name == 'test'}", &ctx).unwrap();
        assert_eq!(result, Value::Bool(true));
    }

    #[test]
    fn test_evaluate_comparison_number() {
        let ctx = make_context();
        let result =
            ExpressionEvaluator::evaluate_string("${input.count > 10}", &ctx).unwrap();
        assert_eq!(result, Value::Bool(true));
    }

    #[test]
    fn test_evaluate_value_recursive() {
        let ctx = make_context();
        let template = json!({
            "name": "${input.name}",
            "items": ["${input.items[0]}", "${input.items[1]}"],
            "nested": {
                "count": "${input.count}"
            }
        });

        let result = ExpressionEvaluator::evaluate_value(&template, &ctx).unwrap();
        assert_eq!(result["name"], "test");
        assert_eq!(result["items"][0], "a");
        assert_eq!(result["items"][1], "b");
        // Note: count becomes a string when interpolated in a string context
    }

    #[test]
    fn test_no_expression() {
        let ctx = make_context();
        let result =
            ExpressionEvaluator::evaluate_string("plain text without expressions", &ctx).unwrap();
        assert_eq!(
            result,
            Value::String("plain text without expressions".to_string())
        );
    }

    #[test]
    fn test_missing_field_returns_null() {
        let ctx = make_context();
        let result =
            ExpressionEvaluator::evaluate_string("${input.nonexistent}", &ctx).unwrap();
        assert_eq!(result, Value::Null);
    }

    #[test]
    fn test_missing_step_returns_null() {
        let ctx = make_context();
        let result =
            ExpressionEvaluator::evaluate_string("${steps.nonexistent.output}", &ctx).unwrap();
        assert_eq!(result, Value::Null);
    }

    #[test]
    fn test_error_unknown_root() {
        let ctx = make_context();
        let result = ExpressionEvaluator::evaluate_string("${unknown.field}", &ctx);
        assert!(result.is_err());
    }

    #[test]
    fn test_error_loop_not_available() {
        let ctx = make_context();
        let result = ExpressionEvaluator::evaluate_string("${loop.item}", &ctx);
        assert!(result.is_err());
    }
}