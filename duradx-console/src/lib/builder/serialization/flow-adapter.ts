/**
 * Workflow Builder — Svelte Flow Adapter
 * Converts between BuilderState and @xyflow/svelte node/edge types
 */

import type { Node, Edge } from '@xyflow/svelte';
import type { BuilderNode, BuilderEdge } from '../types';
import { STEP_TYPE_REGISTRY } from '../constants';

export interface FlowNodeData {
	label: string;
	stepType: BuilderNode['type'];
	description?: string;
	config: BuilderNode['config'];
	colorHex: string;
	icon: string;
	hasErrors?: boolean;
	isSelected?: boolean;
	metadata?: Record<string, unknown>;
}

// Map step types to custom Svelte Flow node types
const FLOW_NODE_TYPE_MAP: Partial<Record<BuilderNode['type'], string>> = {
	condition: 'conditionNode',
	parallel: 'parallelNode',
	loop: 'loopNode'
};

// BuilderNode[] → Svelte Flow Node[]
export function toFlowNodes(nodes: BuilderNode[], selectedId?: string | null): Node[] {
	return nodes.map((node) => {
		const info = STEP_TYPE_REGISTRY[node.type];
		const flowType = FLOW_NODE_TYPE_MAP[node.type] ?? 'builderNode';
		return {
			id: node.id,
			type: flowType,
			position: node.position,
			data: {
				label: node.label,
				stepType: node.type,
				description: node.description,
				config: node.config,
				colorHex: info.colorHex,
				icon: info.icon,
				isSelected: node.id === selectedId,
				metadata: node.metadata
			} satisfies FlowNodeData
		};
	});
}

// BuilderEdge[] → Svelte Flow Edge[]
export function toFlowEdges(edges: BuilderEdge[]): Edge[] {
	return edges.map((edge) => ({
		id: edge.id,
		source: edge.source,
		target: edge.target,
		sourceHandle: edge.sourceHandle ?? undefined,
		targetHandle: edge.targetHandle ?? undefined,
		type: edge.type === 'conditional' ? 'conditionalEdge' : 'defaultEdge',
		label: edge.label,
		animated: edge.type === 'conditional',
		data: {
			edgeType: edge.type,
			condition: edge.condition
		}
	}));
}

// Svelte Flow position change → update builder node position
export function fromFlowNodePosition(
	flowNode: Node
): { id: string; position: { x: number; y: number } } {
	return {
		id: flowNode.id,
		position: { x: flowNode.position.x, y: flowNode.position.y }
	};
}

// Svelte Flow new connection → builder edge
export function fromFlowConnection(connection: {
	source: string;
	target: string;
	sourceHandle?: string | null;
	targetHandle?: string | null;
}): { source: string; target: string; sourceHandle?: string; targetHandle?: string } {
	return {
		source: connection.source,
		target: connection.target,
		sourceHandle: connection.sourceHandle ?? undefined,
		targetHandle: connection.targetHandle ?? undefined
	};
}
