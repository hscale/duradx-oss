/**
 * Workflow Builder — Serializer
 * BuilderState → WorkflowDefinition (for export/save)
 */

import type {
	BuilderState,
	WorkflowDefinition,
	WorkflowStep,
	BuilderNode,
	BuilderEdge,
	ConditionalNext
} from '../types';

export function serialize(state: BuilderState): WorkflowDefinition {
	const { workflow, nodes, edges } = state;

	const steps = nodes.map((node) => nodeToStep(node, edges));

	return {
		id: workflow.id,
		name: workflow.name,
		description: workflow.description || undefined,
		version: workflow.version,
		queueName: workflow.queueName || undefined,
		priority: workflow.priority || undefined,
		timeout: workflow.timeout || undefined,
		retryPolicy: workflow.retryPolicy,
		steps,
		metadata: {},
		updatedAt: new Date().toISOString()
	};
}

function nodeToStep(node: BuilderNode, edges: BuilderEdge[]): WorkflowStep {
	const outgoing = edges.filter((e) => e.source === node.id);

	let next: string | ConditionalNext[] | undefined;

	if (outgoing.length === 0) {
		next = undefined;
	} else if (outgoing.length === 1 && outgoing[0].type === 'default') {
		next = outgoing[0].target;
	} else {
		next = outgoing.map((e) => ({
			condition: e.condition || e.label || 'default',
			target: e.target,
			label: e.label
		}));
	}

	return {
		id: node.id,
		type: node.type,
		label: node.label,
		description: node.description,
		config: node.config,
		next,
		metadata: node.metadata
	};
}

export function serializeToJson(state: BuilderState): string {
	return JSON.stringify(serialize(state), null, 2);
}
