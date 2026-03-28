import type { Node, Edge } from '@xyflow/react';
import type { ChatNode, ChatEdge } from '../types';
import { NODE_REGISTRY } from '../constants';

export interface FlowNodeData {
	label: string; nodeType: ChatNode['type']; description?: string; config: ChatNode['config'];
	colorHex: string; icon: string; hasErrors?: boolean; isSelected?: boolean;
	[key: string]: unknown;
}

const NODE_TYPE_MAP: Partial<Record<ChatNode['type'], string>> = {
	askButtons: 'buttonsNode',
	intentMatch: 'intentNode',
	condition: 'conditionNode',
	aiReply: 'aiReplyNode',
	endChat: 'endChatNode'
};

export function toFlowNodes(nodes: ChatNode[], selectedId?: string | null): Node<FlowNodeData>[] {
	return nodes.map((n) => {
		const info = NODE_REGISTRY[n.type];
		return {
			id: n.id, type: NODE_TYPE_MAP[n.type] ?? 'chatNode', position: n.position,
			data: { label: n.label, nodeType: n.type, description: n.description, config: n.config, colorHex: info.colorHex, icon: info.icon, isSelected: n.id === selectedId }
		};
	});
}

export function toFlowEdges(edges: ChatEdge[]): Edge[] {
	return edges.map((e) => ({
		id: e.id, source: e.source, target: e.target,
		sourceHandle: e.sourceHandle, targetHandle: e.targetHandle,
		type: e.type === 'button' || e.type === 'intent' ? 'chatEdgeAnimated' : 'chatEdge',
		label: e.label, animated: e.type !== 'default',
		data: { edgeType: e.type }
	}));
}

export function fromFlowConnection(c: { source: string; target: string; sourceHandle?: string | null; targetHandle?: string | null }) {
	return { source: c.source, target: c.target, sourceHandle: c.sourceHandle ?? undefined, targetHandle: c.targetHandle ?? undefined };
}
