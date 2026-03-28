import type { ChatBuilderState, ChatbotFlow } from '../types';
import { createDefaultFlowMeta } from '../types';

export function deserialize(flow: ChatbotFlow): ChatBuilderState {
	return {
		flow: { id: flow.id, name: flow.name, description: flow.description || '', version: flow.version, variables: flow.variables ?? {} },
		nodes: flow.nodes, edges: flow.edges,
		selectedNodeId: null, selectedEdgeId: null, isDirty: false, mode: 'select', zoom: 1, pan: { x: 0, y: 0 }
	};
}

export function deserializeFromJson(json: string): ChatBuilderState {
	return deserialize(JSON.parse(json) as ChatbotFlow);
}
