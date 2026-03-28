// Loader for declarative workflow definitions from YAML or JSON files.
//
// Provides functions to load workflow definitions from:
// - YAML strings
// - JSON strings
// - Files (with automatic format detection based on extension)

use crate::declarative::definition::WorkflowDefinition;
use crate::error::{DuradxError, Result};
use std::path::Path;

/// Load a workflow definition from a YAML string.
///
/// # Example
///
/// ```rust,ignore
/// let yaml = r#"
/// name: my_workflow
/// steps:
///   - name: step1
///     type: log
///     config:
///       message: "Hello"
/// "#;
/// let def = load_yaml(yaml)?;
/// ```
pub fn load_yaml(yaml: &str) -> Result<WorkflowDefinition> {
    serde_yaml::from_str(yaml).map_err(|e| {
        DuradxError::DeclarativeParse(format!("failed to parse YAML: {e}"))
    })
}

/// Load a workflow definition from a JSON string.
///
/// # Example
///
/// ```rust,ignore
/// let json = r#"{
///   "name": "my_workflow",
///   "steps": [
///     {
///       "name": "step1",
///       "type": "log",
///       "config": { "message": "Hello" }
///     }
///   ]
/// }"#;
/// let def = load_json(json)?;
/// ```
pub fn load_json(json: &str) -> Result<WorkflowDefinition> {
    serde_json::from_str(json).map_err(|e| {
        DuradxError::DeclarativeParse(format!("failed to parse JSON: {e}"))
    })
}

/// Load a workflow definition from a file.
///
/// Format is auto-detected based on file extension:
/// - `.yaml` or `.yml` → YAML format
/// - `.json` → JSON format
///
/// # Example
///
/// ```rust,ignore
/// let def = load_file("workflows/my_workflow.yaml")?;
/// ```
pub fn load_file(path: impl AsRef<Path>) -> Result<WorkflowDefinition> {
    let path = path.as_ref();
    
    // Read file contents
    let content = std::fs::read_to_string(path).map_err(|e| {
        DuradxError::DeclarativeParse(format!(
            "failed to read file '{}': {e}",
            path.display()
        ))
    })?;
    
    // Detect format from extension
    let extension = path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|s| s.to_lowercase())
        .unwrap_or_default();
    
    match extension.as_str() {
        "yaml" | "yml" => load_yaml(&content),
        "json" => load_json(&content),
        _ => {
            // Try YAML first (it's a superset of JSON)
            load_yaml(&content).or_else(|_| load_json(&content)).map_err(|_| {
                DuradxError::DeclarativeParse(format!(
                    "failed to parse file '{}': unknown format (use .yaml, .yml, or .json extension)",
                    path.display()
                ))
            })
        }
    }
}

/// Load multiple workflow definitions from a directory.
///
/// Recursively scans the directory for .yaml, .yml, and .json files
/// and loads each as a workflow definition.
///
/// # Example
///
/// ```rust,ignore
/// let defs = load_directory("workflows/")?;
/// for def in defs {
///     println!("Loaded workflow: {}", def.name);
/// }
/// ```
pub fn load_directory(path: impl AsRef<Path>) -> Result<Vec<WorkflowDefinition>> {
    let path = path.as_ref();
    
    if !path.is_dir() {
        return Err(DuradxError::DeclarativeParse(format!(
            "'{}' is not a directory",
            path.display()
        )));
    }
    
    let mut definitions = Vec::new();
    
    for entry in std::fs::read_dir(path).map_err(|e| {
        DuradxError::DeclarativeParse(format!(
            "failed to read directory '{}': {e}",
            path.display()
        ))
    })? {
        let entry = entry.map_err(|e| {
            DuradxError::DeclarativeParse(format!("failed to read directory entry: {e}"))
        })?;
        
        let entry_path = entry.path();
        
        if entry_path.is_dir() {
            // Recursively load from subdirectories
            definitions.extend(load_directory(&entry_path)?);
        } else if entry_path.is_file() {
            // Check if it's a supported file type
            let extension = entry_path
                .extension()
                .and_then(|ext| ext.to_str())
                .map(|s| s.to_lowercase())
                .unwrap_or_default();
            
            if matches!(extension.as_str(), "yaml" | "yml" | "json") {
                match load_file(&entry_path) {
                    Ok(def) => definitions.push(def),
                    Err(e) => {
                        tracing::warn!(
                            "failed to load workflow from '{}': {e}",
                            entry_path.display()
                        );
                    }
                }
            }
        }
    }
    
    Ok(definitions)
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_load_yaml() {
        let yaml = r#"
name: test_workflow
description: A test workflow
steps:
  - name: step1
    type: log
    config:
      message: "Hello"
  - name: step2
    type: transform
    config:
      output: "${steps.step1.output}"
"#;

        let def = load_yaml(yaml).unwrap();
        assert_eq!(def.name, "test_workflow");
        assert_eq!(def.description, Some("A test workflow".to_string()));
        assert_eq!(def.steps.len(), 2);
        assert_eq!(def.steps[0].name, "step1");
        assert_eq!(def.steps[0].step_type, "log");
    }

    #[test]
    fn test_load_json() {
        let json = r#"{
            "name": "test_workflow",
            "description": "A test workflow",
            "steps": [
                {
                    "name": "step1",
                    "type": "log",
                    "config": { "message": "Hello" }
                }
            ]
        }"#;

        let def = load_json(json).unwrap();
        assert_eq!(def.name, "test_workflow");
        assert_eq!(def.steps.len(), 1);
    }

    #[test]
    fn test_load_yaml_with_defaults() {
        let yaml = r#"
name: minimal_workflow
steps:
  - name: step1
    type: log
    config:
      message: "Hello"
"#;

        let def = load_yaml(yaml).unwrap();
        assert_eq!(def.name, "minimal_workflow");
        assert_eq!(def.max_retries, 50); // default
        assert!(def.description.is_none());
        assert!(def.output.is_none());
    }

    #[test]
    fn test_load_yaml_with_retry_config() {
        let yaml = r#"
name: retry_workflow
steps:
  - name: step1
    type: http
    config:
      method: GET
      url: "https://api.example.com"
    timeout_ms: 5000
    retry:
      max_retries: 3
      base_interval_ms: 100
      backoff_factor: 2.0
"#;

        let def = load_yaml(yaml).unwrap();
        let step = &def.steps[0];
        assert_eq!(step.timeout_ms, Some(5000));
        
        let retry = step.retry.as_ref().unwrap();
        assert_eq!(retry.max_retries, Some(3));
        assert_eq!(retry.base_interval_ms, Some(100));
        assert_eq!(retry.backoff_factor, Some(2.0));
    }

    #[test]
    fn test_load_yaml_invalid() {
        let yaml = "this is not: valid: yaml: {{{{";
        let result = load_yaml(yaml);
        assert!(result.is_err());
    }

    #[test]
    fn test_load_json_invalid() {
        let json = "{ not valid json }";
        let result = load_json(json);
        assert!(result.is_err());
    }

    #[test]
    fn test_load_yaml_missing_required_field() {
        let yaml = r#"
description: No name field
steps: []
"#;

        let result = load_yaml(yaml);
        assert!(result.is_err());
    }
}