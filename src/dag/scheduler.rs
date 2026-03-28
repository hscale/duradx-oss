// DAG scheduler — executes DAG nodes with topological ordering and bounded parallelism.
//
// Integrates with the existing WorkflowContext checkpoint system via path-based
// step IDs (step_id_text). Each node's output is checkpointed as a durable step,
// making DAG execution replayable after crashes.

use crate::dag::{DagNode, DagWorkflow, FailurePolicy, NodeState, NodeStatus};
use crate::declarative::handler::StepExecutionContext;
use crate::declarative::expression::ExpressionContext;
use crate::declarative::StepHandlerRegistry;
use crate::error::{DuradxError, Result};
use crate::step::StepConfig;
use crate::workflow::WorkflowContext;

use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::{Mutex, Semaphore};
use tracing::{debug, error, info, warn};

/// Execute a DAG workflow within a WorkflowContext.
///
/// Each node is executed as a durable step using the node ID as `step_id_text`.
/// Nodes are scheduled in topological order with bounded parallelism.
///
/// The DAG must already be validated at registration time — no re-validation here.
pub async fn execute_dag(
    wf_ctx: &WorkflowContext,
    dag: &DagWorkflow,
    input: serde_json::Value,
    handlers: &StepHandlerRegistry,
) -> Result<serde_json::Value> {
    // Record DAG metadata (node IDs + dependencies) as a checkpoint step.
    // This lets the state endpoint reconstruct the dependency graph for UI rendering.
    let dag_meta: serde_json::Value = serde_json::json!(dag.nodes.iter().map(|n| {
        serde_json::json!({ "id": n.id, "depends_on": n.deps })
    }).collect::<Vec<_>>());
    let meta_step_config = StepConfig::new()
        .with_name("__dag_meta__")
        .with_step_id_text("__dag_meta__");
    let _: serde_json::Value = wf_ctx
        .run_as_step("__dag_meta__", &meta_step_config, {
            let dag_meta = dag_meta.clone();
            move || {
                let dag_meta = dag_meta.clone();
                async move { Ok(dag_meta) }
            }
        })
        .await?;

    let semaphore = Arc::new(Semaphore::new(dag.max_parallel));
    let node_states: Arc<Mutex<HashMap<String, NodeState>>> = Arc::new(Mutex::new(HashMap::new()));

    // Initialize all node states
    {
        let mut states = node_states.lock().await;
        for node in &dag.nodes {
            states.insert(
                node.id.clone(),
                NodeState {
                    id: node.id.clone(),
                    status: NodeStatus::Pending,
                    output: None,
                    error: None,
                    started_at: None,
                    completed_at: None,
                },
            );
        }
    }

    // Reuse the DAG's own graph builder
    let (adjacency, in_degree) = dag.build_graph();

    // Build owned dependents map for spawned tasks
    let dependents: HashMap<String, Vec<String>> = adjacency
        .iter()
        .map(|(k, v)| (k.to_string(), v.iter().map(|s| s.to_string()).collect()))
        .collect();

    // Build node lookup
    let node_map: HashMap<&str, &DagNode> =
        dag.nodes.iter().map(|n| (n.id.as_str(), n)).collect();

    // Track remaining in-degree for ready-set computation
    let remaining_in_degree: Arc<Mutex<HashMap<String, usize>>> = Arc::new(Mutex::new(
        in_degree.iter().map(|(k, v)| (k.to_string(), *v)).collect(),
    ));

    // Find initially ready nodes (no deps)
    let mut ready: Vec<String> = in_degree
        .iter()
        .filter(|(_, &d)| d == 0)
        .map(|(id, _)| id.to_string())
        .collect();

    // Track whether we should fail fast
    let should_cancel = Arc::new(tokio::sync::watch::Sender::new(false));

    let total_nodes = dag.nodes.len();
    let completed_count = Arc::new(std::sync::atomic::AtomicUsize::new(0));

    // Main scheduling loop
    let mut pending_handles: Vec<tokio::task::JoinHandle<Result<(String, serde_json::Value)>>> =
        Vec::new();

    loop {
        // Check if all nodes are done
        if completed_count.load(std::sync::atomic::Ordering::SeqCst) >= total_nodes {
            break;
        }

        // Check cancellation
        if *should_cancel.borrow() {
            for handle in &pending_handles {
                handle.abort();
            }
            break;
        }

        // Spawn ready nodes
        let nodes_to_spawn: Vec<String> = ready.drain(..).collect();
        for node_id in nodes_to_spawn {
            let node = match node_map.get(node_id.as_str()) {
                Some(n) => (*n).clone(),
                None => continue,
            };

            // Update state to Running
            {
                let mut states = node_states.lock().await;
                if let Some(state) = states.get_mut(&node_id) {
                    state.status = NodeStatus::Running;
                    state.started_at = Some(now_epoch_ms());
                }
            }

            let sem = semaphore.clone();
            let wf = wf_ctx.clone();
            let node_st = node_states.clone();
            let cancel_tx = should_cancel.clone();
            let completed = completed_count.clone();
            let remaining = remaining_in_degree.clone();
            let input_clone = input.clone();

            // Build dependents list for this node (owned)
            let node_dependents: Vec<String> = dependents
                .get(&node_id)
                .cloned()
                .unwrap_or_default();

            // Get handler for this node
            let handler = match handlers.get(&node.handler_name) {
                Some(h) => h,
                None => {
                    error!(node_id = %node_id, handler = %node.handler_name, "unknown handler");
                    let mut states = node_states.lock().await;
                    if let Some(state) = states.get_mut(&node_id) {
                        state.status = NodeStatus::Failed;
                        state.error = Some(format!("unknown handler: {}", node.handler_name));
                        state.completed_at = Some(now_epoch_ms());
                    }
                    completed.fetch_add(1, std::sync::atomic::Ordering::SeqCst);

                    match node.on_failure {
                        FailurePolicy::FailFast => {
                            let _ = cancel_tx.send(true);
                        }
                        FailurePolicy::Continue => {
                            let mut new_ready =
                                unblock_dependents(&node_dependents, &remaining).await;
                            ready.append(&mut new_ready);
                        }
                    }
                    continue;
                }
            };

            // Collect only dependency outputs (not the full map)
            let dep_outputs: HashMap<String, serde_json::Value> = {
                let states = node_st.lock().await;
                node.deps.iter().filter_map(|dep_id| {
                    states.get(dep_id).and_then(|s| {
                        s.output.as_ref().map(|o| (dep_id.clone(), o.clone()))
                    })
                }).collect()
            };

            let handle = tokio::spawn(async move {
                let _permit = sem.acquire().await.map_err(|_| {
                    DuradxError::Internal("DAG semaphore closed".to_string())
                })?;

                // Build expression context with dependency outputs only
                let expr_ctx = ExpressionContext {
                    input: input_clone,
                    steps: dep_outputs,
                    loop_ctx: None,
                };

                let step_config = StepConfig::new()
                    .with_name(&node.id)
                    .with_step_id_text(&node.id);

                let node_id_owned = node.id.clone();
                let result = wf
                    .run_as_step::<serde_json::Value, _, _>(
                        &node_id_owned,
                        &step_config,
                        || {
                            let h = handler.clone();
                            let ctx = StepExecutionContext::new(
                                &node_id_owned,
                                &node.config,
                                &expr_ctx,
                                &wf,
                                node.timeout_ms,
                            );
                            async move { h.execute(ctx).await }
                        },
                    )
                    .await;

                match result {
                    Ok(output) => {
                        {
                            let mut states = node_st.lock().await;
                            if let Some(state) = states.get_mut(&node_id_owned) {
                                state.status = NodeStatus::Completed;
                                state.output = Some(output.clone());
                                state.completed_at = Some(now_epoch_ms());
                            }
                        }
                        completed.fetch_add(1, std::sync::atomic::Ordering::SeqCst);

                        let _newly_ready =
                            unblock_dependents(&node_dependents, &remaining).await;
                        debug!(node_id = %node_id_owned, "DAG node completed");
                        Ok((node_id_owned, output))
                    }
                    Err(e) => {
                        error!(node_id = %node_id_owned, error = %e, "DAG node failed");
                        {
                            let mut states = node_st.lock().await;
                            if let Some(state) = states.get_mut(&node_id_owned) {
                                state.status = NodeStatus::Failed;
                                state.error = Some(e.to_string());
                                state.completed_at = Some(now_epoch_ms());
                            }
                        }
                        completed.fetch_add(1, std::sync::atomic::Ordering::SeqCst);

                        match node.on_failure {
                            FailurePolicy::FailFast => {
                                let _ = cancel_tx.send(true);
                            }
                            FailurePolicy::Continue => {
                                let _ = unblock_dependents(
                                    &node_dependents,
                                    &remaining,
                                )
                                .await;
                            }
                        }

                        Err(e)
                    }
                }
            });

            pending_handles.push(handle);
        }

        // If no ready nodes and handles are pending, wait for one to complete
        if ready.is_empty() && !pending_handles.is_empty() {
            let (result, _index, remaining_handles) =
                futures_util::future::select_all(pending_handles).await;

            pending_handles = remaining_handles;

            match result {
                Ok(Ok((node_id, _output))) => {
                    let node_deps: Vec<String> = dependents
                        .get(&node_id)
                        .cloned()
                        .unwrap_or_default();

                    let mut new_ready =
                        check_ready_nodes(&node_deps, &remaining_in_degree).await;
                    ready.append(&mut new_ready);
                }
                Ok(Err(_)) => {
                    if *should_cancel.borrow() {
                        break;
                    }
                    // For Continue policy, check all potential dependents
                    let deg = remaining_in_degree.lock().await;
                    let states = node_states.lock().await;
                    for (id, &degree) in deg.iter() {
                        if degree == 0 {
                            if let Some(state) = states.get(id) {
                                if state.status == NodeStatus::Pending {
                                    ready.push(id.clone());
                                }
                            }
                        }
                    }
                }
                Err(join_err) => {
                    warn!(error = %join_err, "DAG node task panicked");
                    if *should_cancel.borrow() {
                        break;
                    }
                }
            }
        } else if ready.is_empty() && pending_handles.is_empty() {
            break;
        }

        tokio::task::yield_now().await;
    }

    // Collect final results from node_states (single source of truth)
    let states = node_states.lock().await;

    if *should_cancel.borrow() {
        let failed_nodes: Vec<&str> = states
            .values()
            .filter(|s| s.status == NodeStatus::Failed)
            .map(|s| s.id.as_str())
            .collect();
        return Err(DuradxError::Internal(format!(
            "DAG workflow '{}' failed: nodes {:?} failed",
            dag.name, failed_nodes
        )));
    }

    // Build result from node_states outputs
    let outputs: serde_json::Map<String, serde_json::Value> = states
        .values()
        .filter_map(|s| s.output.as_ref().map(|o| (s.id.clone(), o.clone())))
        .collect();

    let completed_n = states.values().filter(|s| s.status == NodeStatus::Completed).count();
    let failed_n = states.values().filter(|s| s.status == NodeStatus::Failed).count();

    let result = serde_json::json!({
        "nodes": outputs,
        "completed": completed_n,
        "failed": failed_n,
        "total": dag.nodes.len(),
    });

    info!(workflow = %dag.name, completed = completed_n, failed = failed_n, "DAG workflow execution complete");

    Ok(result)
}

/// Decrement in-degree for dependents of a completed node, returning newly ready node IDs.
async fn unblock_dependents(
    dependents: &[String],
    remaining_in_degree: &Arc<Mutex<HashMap<String, usize>>>,
) -> Vec<String> {
    let mut ready = Vec::new();
    let mut degrees = remaining_in_degree.lock().await;
    for dep_id in dependents {
        if let Some(degree) = degrees.get_mut(dep_id) {
            if *degree > 0 {
                *degree -= 1;
                if *degree == 0 {
                    ready.push(dep_id.clone());
                }
            }
        }
    }
    ready
}

/// Check which of the given node IDs are now ready (in-degree == 0).
async fn check_ready_nodes(
    candidates: &[String],
    remaining_in_degree: &Arc<Mutex<HashMap<String, usize>>>,
) -> Vec<String> {
    let degrees = remaining_in_degree.lock().await;
    candidates
        .iter()
        .filter(|id| degrees.get(id.as_str()).copied().unwrap_or(1) == 0)
        .cloned()
        .collect()
}

fn now_epoch_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}
