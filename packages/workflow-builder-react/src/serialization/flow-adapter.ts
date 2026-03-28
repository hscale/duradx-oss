import type { Node, Edge } from '@xyflow/react';
import type { BuilderNode, BuilderEdge } from '../types';
import { NODE_TYPE_REGISTRY } from '../constants';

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
	[key: string]: unknown;
}

const FLOW_NODE_TYPE_MAP: Partial<Record<BuilderNode['type'], string>> = {
	condition: 'conditionNode',
	parallel: 'parallelNode',
	loop: 'loopNode'
};

export function toFlowNodes(nodes: BuilderNode[], selectedId?: string | null): Node<FlowNodeData>[] {
	return nodes.map((node) => {
		const info = NODE_TYPE_REGISTRY[node.type];
		return {
			id: node.id,
			type: FLOW_NODE_TYPE_MAP[node.type] ?? 'builderNode',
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
			}
		};
	});
}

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
		data: { edgeType: edge.type, condition: edge.condition }
	}));
}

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
