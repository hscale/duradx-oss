// DAG-native workflow engine — topological scheduling with bounded parallelism.
//
// Provides:
// - DagWorkflow / DagNode / FailurePolicy types
// - Graph validation (cycle detection, missing deps)
// - Topological scheduler with semaphore-bounded parallel execution
// - Checkpoint integration via path-based step IDs

pub mod expand;
pub mod scheduler;

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};

use crate::error::{DuradxError, Result};

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

/// A DAG-based workflow definition.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DagWorkflow {
    /// Unique workflow name.
    pub name: String,
    /// Nodes in the DAG.
    pub nodes: Vec<DagNode>,
    /// Maximum parallel node executions (default: 64).
    #[serde(default = "default_max_parallel")]
    pub max_parallel: usize,
}

fn default_max_parallel() -> usize {
    64
}

/// A single node in the DAG.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DagNode {
    /// Unique node ID within the workflow (used as step_id_text).
    pub id: String,
    /// Node IDs that must complete before this node runs.
    #[serde(default)]
    pub deps: Vec<String>,
    /// Step handler type (e.g., "http", "transform", "llm", "workflow").
    #[serde(rename = "type")]
    pub handler_name: String,
    /// Handler-specific configuration (JSON value).
    #[serde(default)]
    pub config: serde_json::Value,
    /// What to do if this node fails.
    #[serde(default)]
    pub on_failure: FailurePolicy,
    /// Max concurrent instances (for future dynamic expansion within this node).
    pub max_concurrency: Option<usize>,
    /// Optional per-node retry configuration.
    pub retry: Option<NodeRetryConfig>,
    /// Optional timeout in milliseconds.
    pub timeout_ms: Option<u64>,
}

/// What to do when a DAG node fails.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum FailurePolicy {
    /// Cancel all in-flight siblings, fail the workflow.
    #[default]
    FailFast,
    /// Siblings continue; failed node marked as error; workflow completes with partial results.
    Continue,
}

/// Per-node retry configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NodeRetryConfig {
    pub max_retries: Option<i32>,
    pub base_interval_ms: Option<u64>,
    pub max_interval_ms: Option<u64>,
    pub backoff_factor: Option<f64>,
}

/// Status of a single node during execution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum NodeStatus {
    Pending,
    Running,
    Completed,
    Failed,
    Cancelled,
}

/// Runtime state for a node.
#[derive(Debug, Clone)]
pub struct NodeState {
    pub id: String,
    pub status: NodeStatus,
    pub output: Option<serde_json::Value>,
    pub error: Option<String>,
    pub started_at: Option<i64>,
    pub completed_at: Option<i64>,
}

// ---------------------------------------------------------------------------
// Validation
// ---------------------------------------------------------------------------

impl DagWorkflow {
    /// Validate the DAG: check for duplicate IDs, missing deps, and cycles.
    pub fn validate(&self) -> Result<()> {
        if self.nodes.is_empty() {
            return Err(DuradxError::Internal(
                "DAG workflow has no nodes".to_string(),
            ));
        }

        // Check for duplicate node IDs
        let mut seen = HashSet::new();
        for node in &self.nodes {
            if !seen.insert(&node.id) {
                return Err(DuradxError::Internal(format!(
                    "duplicate node ID '{}' in DAG workflow '{}'",
                    node.id, self.name
                )));
            }
        }

        // Check for missing dependencies
        let node_ids: HashSet<&str> = self.nodes.iter().map(|n| n.id.as_str()).collect();
        for node in &self.nodes {
            for dep in &node.deps {
                if !node_ids.contains(dep.as_str()) {
                    return Err(DuradxError::Internal(format!(
                        "node '{}' depends on non-existent node '{}' in DAG workflow '{}'",
                        node.id, dep, self.name
                    )));
                }
            }
        }

        // Cycle detection — topological_order returns Err on cycle
        self.topological_order()?;

        Ok(())
    }

    /// Build adjacency and in-degree maps from the node list.
    /// Shared by topological_order and the scheduler.
    pub fn build_graph(&self) -> (HashMap<&str, Vec<&str>>, HashMap<&str, usize>) {
        let mut in_degree: HashMap<&str, usize> = HashMap::new();
        let mut adjacency: HashMap<&str, Vec<&str>> = HashMap::new();

        for node in &self.nodes {
            in_degree.entry(node.id.as_str()).or_insert(0);
            adjacency.entry(node.id.as_str()).or_default();
            for dep in &node.deps {
                adjacency.entry(dep.as_str()).or_default().push(node.id.as_str());
                *in_degree.entry(node.id.as_str()).or_insert(0) += 1;
            }
        }

        (adjacency, in_degree)
    }

    /// Return nodes in topological order (BFS via Kahn's algorithm).
    /// Returns Err if a cycle is detected.
    pub fn topological_order(&self) -> Result<Vec<&str>> {
        let (adjacency, mut in_degree) = self.build_graph();

        let mut queue: VecDeque<&str> = VecDeque::new();
        for (id, &degree) in &in_degree {
            if degree == 0 {
                queue.push_back(id);
            }
        }

        let mut order = Vec::with_capacity(self.nodes.len());
        while let Some(node_id) = queue.pop_front() {
            order.push(node_id);
            if let Some(dependents) = adjacency.get(node_id) {
                for &dependent in dependents {
                    if let Some(degree) = in_degree.get_mut(dependent) {
                        *degree -= 1;
                        if *degree == 0 {
                            queue.push_back(dependent);
                        }
                    }
                }
            }
        }

        if order.len() != self.nodes.len() {
            return Err(DuradxError::Internal(format!(
                "cycle detected in DAG workflow '{}': {} of {} nodes are part of a cycle",
                self.name,
                self.nodes.len() - order.len(),
                self.nodes.len()
            )));
        }

        Ok(order)
    }

    /// Get a node by ID.
    pub fn get_node(&self, id: &str) -> Option<&DagNode> {
        self.nodes.iter().find(|n| n.id == id)
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn make_node(id: &str, deps: Vec<&str>) -> DagNode {
        DagNode {
            id: id.to_string(),
            deps: deps.into_iter().map(String::from).collect(),
            handler_name: "http".to_string(),
            config: serde_json::Value::Null,
            on_failure: FailurePolicy::FailFast,
            max_concurrency: None,
            retry: None,
            timeout_ms: None,
        }
    }

    #[test]
    fn test_valid_dag() {
        let dag = DagWorkflow {
            name: "test".to_string(),
            nodes: vec![
                make_node("a", vec![]),
                make_node("b", vec!["a"]),
                make_node("c", vec!["a"]),
                make_node("d", vec!["b", "c"]),
            ],
            max_parallel: 4,
        };
        assert!(dag.validate().is_ok());
    }

    #[test]
    fn test_cycle_detection() {
        let dag = DagWorkflow {
            name: "test".to_string(),
            nodes: vec![
                make_node("a", vec!["c"]),
                make_node("b", vec!["a"]),
                make_node("c", vec!["b"]),
            ],
            max_parallel: 4,
        };
        let err = dag.validate().unwrap_err();
        assert!(err.to_string().contains("cycle detected"));
    }

    #[test]
    fn test_duplicate_node_id() {
        let dag = DagWorkflow {
            name: "test".to_string(),
            nodes: vec![
                make_node("a", vec![]),
                make_node("a", vec![]),
            ],
            max_parallel: 4,
        };
        let err = dag.validate().unwrap_err();
        assert!(err.to_string().contains("duplicate node ID"));
    }

    #[test]
    fn test_missing_dependency() {
        let dag = DagWorkflow {
            name: "test".to_string(),
            nodes: vec![
                make_node("a", vec![]),
                make_node("b", vec!["nonexistent"]),
            ],
            max_parallel: 4,
        };
        let err = dag.validate().unwrap_err();
        assert!(err.to_string().contains("non-existent node"));
    }

    #[test]
    fn test_topological_order() {
        let dag = DagWorkflow {
            name: "test".to_string(),
            nodes: vec![
                make_node("a", vec![]),
                make_node("b", vec!["a"]),
                make_node("c", vec!["a"]),
                make_node("d", vec!["b", "c"]),
            ],
            max_parallel: 4,
        };
        let order = dag.topological_order().unwrap();
        assert_eq!(order[0], "a");
        assert_eq!(order[3], "d");
        // b and c can be in any order
        assert!(order.contains(&"b"));
        assert!(order.contains(&"c"));
    }

    #[test]
    fn test_empty_dag() {
        let dag = DagWorkflow {
            name: "test".to_string(),
            nodes: vec![],
            max_parallel: 4,
        };
        let err = dag.validate().unwrap_err();
        assert!(err.to_string().contains("no nodes"));
    }
}
