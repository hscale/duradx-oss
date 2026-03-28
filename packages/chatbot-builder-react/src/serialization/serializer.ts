import type { ChatBuilderState, ChatbotFlow } from '../types';

export function serialize(state: ChatBuilderState): ChatbotFlow {
	return {
		id: state.flow.id, name: state.flow.name, description: state.flow.description || undefined,
		version: state.flow.version, nodes: state.nodes, edges: state.edges,
		variables: Object.keys(state.flow.variables).length > 0 ? state.flow.variables : undefined,
		updatedAt: new Date().toISOString()
	};
}

export function serializeToJson(state: ChatBuilderState): string {
	return JSON.stringify(serialize(state), null, 2);
}
