/**
 * Workflow Builder — Pure Validation Functions
 */

import type {
	ValidationIssue,
	BuilderNode,
	BuilderEdge,
	WorkflowMeta,
	ActivityConfig,
	HttpCallConfig,
	ConditionConfig,
	ChildWorkflowConfig,
	SignalConfig,
	CompensationConfig,
	NotifyConfig
} from '../types';

export function validateWorkflow(
	nodes: BuilderNode[],
	edges: BuilderEdge[],
	workflow: WorkflowMeta
): ValidationIssue[] {
	const issues: ValidationIssue[] = [];

	// Workflow-level
	if (!workflow.name.trim()) {
		issues.push({
			id: 'wf_name',
			severity: 'error',
			message: 'Workflow name is required'
		});
	}

	if (nodes.length === 0) {
		issues.push({
			id: 'wf_empty',
			severity: 'warning',
			message: 'Workflow has no steps'
		});
		return issues;
	}

	// Check for orphan nodes (no incoming or outgoing edges)
	const nodeIds = new Set(nodes.map((n) => n.id));
	const sources = new Set(edges.map((e) => e.source));
	const targets = new Set(edges.map((e) => e.target));

	for (const node of nodes) {
		if (!sources.has(node.id) && !targets.has(node.id) && nodes.length > 1) {
			issues.push({
				id: `orphan_${node.id}`,
				nodeId: node.id,
				severity: 'warning',
				message: `"${node.label}" is not connected to any other step`
			});
		}
	}

	// Check for start nodes (no incoming) — should have exactly one for linear flows
	const startNodes = nodes.filter((n) => !targets.has(n.id));
	if (startNodes.length === 0 && nodes.length > 0) {
		issues.push({
			id: 'wf_no_start',
			severity: 'error',
			message: 'Workflow has no starting step (all steps have incoming connections, creating a cycle)'
		});
	}

	// Check edges reference valid nodes
	for (const edge of edges) {
		if (!nodeIds.has(edge.source)) {
			issues.push({
				id: `edge_src_${edge.id}`,
				edgeId: edge.id,
				severity: 'error',
				message: `Edge source "${edge.source}" does not exist`
			});
		}
		if (!nodeIds.has(edge.target)) {
			issues.push({
				id: `edge_tgt_${edge.id}`,
				edgeId: edge.id,
				severity: 'error',
				message: `Edge target "${edge.target}" does not exist`
			});
		}
	}

	// Detect cycles (simple DFS)
	if (hasCycle(nodes, edges)) {
		issues.push({
			id: 'wf_cycle',
			severity: 'warning',
			message: 'Workflow contains a cycle — ensure this is intentional (e.g., loop)'
		});
	}

	// Per-node validation
	for (const node of nodes) {
		issues.push(...validateNode(node));
	}

	return issues;
}

function validateNode(node: BuilderNode): ValidationIssue[] {
	const issues: ValidationIssue[] = [];

	if (!node.label.trim()) {
		issues.push({
			id: `node_label_${node.id}`,
			nodeId: node.id,
			severity: 'error',
			message: 'Step label is required',
			field: 'label'
		});
	}

	switch (node.type) {
		case 'activity': {
			const cfg = node.config as ActivityConfig;
			if (!cfg.functionName?.trim()) {
				issues.push({
					id: `node_fn_${node.id}`,
					nodeId: node.id,
					severity: 'error',
					message: 'Activity function name is required',
					field: 'functionName'
				});
			}
			break;
		}
		case 'httpCall': {
			const cfg = node.config as HttpCallConfig;
			if (!cfg.url?.trim()) {
				issues.push({
					id: `node_url_${node.id}`,
					nodeId: node.id,
					severity: 'error',
					message: 'HTTP URL is required',
					field: 'url'
				});
			}
			break;
		}
		case 'condition': {
			const cfg = node.config as ConditionConfig;
			if (!cfg.expression?.trim()) {
				issues.push({
					id: `node_expr_${node.id}`,
					nodeId: node.id,
					severity: 'error',
					message: 'Condition expression is required',
					field: 'expression'
				});
			}
			break;
		}
		case 'childWorkflow': {
			const cfg = node.config as ChildWorkflowConfig;
			if (!cfg.workflowName?.trim()) {
				issues.push({
					id: `node_wfname_${node.id}`,
					nodeId: node.id,
					severity: 'error',
					message: 'Child workflow name is required',
					field: 'workflowName'
				});
			}
			break;
		}
		case 'signal': {
			const cfg = node.config as SignalConfig;
			if (!cfg.signalName?.trim()) {
				issues.push({
					id: `node_sig_${node.id}`,
					nodeId: node.id,
					severity: 'error',
					message: 'Signal name is required',
					field: 'signalName'
				});
			}
			break;
		}
		case 'compensation': {
			const cfg = node.config as CompensationConfig;
			if (!cfg.functionName?.trim()) {
				issues.push({
					id: `node_comp_${node.id}`,
					nodeId: node.id,
					severity: 'error',
					message: 'Compensation function name is required',
					field: 'functionName'
				});
			}
			break;
		}
		case 'notify': {
			const cfg = node.config as NotifyConfig;
			if (!cfg.target?.trim()) {
				issues.push({
					id: `node_notif_${node.id}`,
					nodeId: node.id,
					severity: 'error',
					message: 'Notification target is required',
					field: 'target'
				});
			}
			break;
		}
	}

	return issues;
}

function hasCycle(nodes: BuilderNode[], edges: BuilderEdge[]): boolean {
	const adj = new Map<string, string[]>();
	for (const n of nodes) adj.set(n.id, []);
	for (const e of edges) {
		adj.get(e.source)?.push(e.target);
	}

	const visited = new Set<string>();
	const inStack = new Set<string>();

	function dfs(id: string): boolean {
		visited.add(id);
		inStack.add(id);
		for (const neighbor of adj.get(id) ?? []) {
			if (inStack.has(neighbor)) return true;
			if (!visited.has(neighbor) && dfs(neighbor)) return true;
		}
		inStack.delete(id);
		return false;
	}

	for (const n of nodes) {
		if (!visited.has(n.id) && dfs(n.id)) return true;
	}

	return false;
}
