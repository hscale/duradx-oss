/**
 * Workflow Builder — Deserializer
 * WorkflowDefinition → BuilderState (for import/load)
 */

import type {
	BuilderState,
	WorkflowDefinition,
	BuilderNode,
	BuilderEdge,
	ConditionalNext,
	EdgeType
} from '../types';
import { createDefaultRetryPolicy } from '../types';
import { NODE_SPACING_X, NODE_SPACING_Y } from '../constants';

export function deserialize(definition: WorkflowDefinition): BuilderState {
	const nodes = layoutNodes(definition.steps.map(stepToNode));
	const edges = buildEdges(definition.steps);

	return {
		workflow: {
			id: definition.id,
			name: definition.name,
			description: definition.description || '',
			version: definition.version,
			queueName: definition.queueName || 'default',
			priority: definition.priority || 0,
			timeout: definition.timeout || 3600,
			retryPolicy: definition.retryPolicy || createDefaultRetryPolicy()
		},
		nodes,
		edges,
		selectedNodeId: null,
		selectedEdgeId: null,
		isDirty: false,
		mode: 'select',
		zoom: 1,
		pan: { x: 0, y: 0 }
	};
}

function stepToNode(step: (typeof deserialize extends (d: infer D) => unknown ? D : never)['steps'][number]): BuilderNode {
	return {
		id: step.id,
		type: step.type,
		label: step.label,
		description: step.description,
		config: step.config,
		position: { x: 0, y: 0 }, // will be laid out
		metadata: step.metadata
	};
}

function buildEdges(steps: WorkflowDefinition['steps']): BuilderEdge[] {
	const edges: BuilderEdge[] = [];

	for (const step of steps) {
		if (!step.next) continue;

		if (typeof step.next === 'string') {
			edges.push({
				id: `edge_${step.id}_${step.next}`,
				source: step.id,
				target: step.next,
				type: 'default'
			});
		} else {
			for (const branch of step.next as ConditionalNext[]) {
				edges.push({
					id: `edge_${step.id}_${branch.target}`,
					source: step.id,
					target: branch.target,
					type: 'conditional',
					label: branch.label || branch.condition,
					condition: branch.condition
				});
			}
		}
	}

	return edges;
}

function layoutNodes(nodes: BuilderNode[]): BuilderNode[] {
	// Simple top-down layout
	return nodes.map((node, i) => ({
		...node,
		position: {
			x: 100 + (i % 3) * NODE_SPACING_X,
			y: 100 + Math.floor(i / 3) * NODE_SPACING_Y
		}
	}));
}

export function deserializeFromJson(json: string): BuilderState {
	const definition = JSON.parse(json) as WorkflowDefinition;
	return deserialize(definition);
}
