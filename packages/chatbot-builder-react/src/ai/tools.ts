import type { AnthropicTool, ToolResult } from './types';
import type { ChatNodeType, ChatEdge } from '../types';
import { useChatBuilderStore } from '../store/builder-store';
import { useValidationStore } from '../store/validation-store';
import { NODE_REGISTRY } from '../constants';

const NODE_TYPES = Object.keys(NODE_REGISTRY).join(', ');

export function getToolDefinitions(): AnthropicTool[] {
	return [
		{
			name: 'add_node',
			description: 'Add a chatbot node to the canvas. Returns the node ID.',
			input_schema: {
				type: 'object',
				properties: {
					type: { type: 'string', description: `Node type: ${NODE_TYPES}`, enum: Object.keys(NODE_REGISTRY) },
					label: { type: 'string', description: 'Display label' },
					description: { type: 'string', description: 'Optional description' },
					config_json: { type: 'string', description: 'REQUIRED. JSON string of node config.' }
				},
				required: ['type', 'label', 'config_json']
			}
		},
		{
			name: 'connect_nodes',
			description: 'Connect two nodes. For button nodes, use source_handle="btn_{buttonId}".',
			input_schema: {
				type: 'object',
				properties: {
					source_id: { type: 'string' }, target_id: { type: 'string' },
					source_handle: { type: 'string', description: 'Handle ID (e.g. btn_order, intent_greeting, true, false, fallback)' },
					label: { type: 'string' },
					type: { type: 'string', enum: ['default', 'button', 'intent', 'condition'] }
				},
				required: ['source_id', 'target_id']
			}
		},
		{
			name: 'edit_node',
			description: 'Edit a node label, description, or config.',
			input_schema: {
				type: 'object',
				properties: {
					node_id: { type: 'string' }, label: { type: 'string' },
					description: { type: 'string' }, config_json: { type: 'string' }
				},
				required: ['node_id']
			}
		},
		{
			name: 'delete_node',
			description: 'Delete a node and its connections.',
			input_schema: { type: 'object', properties: { node_id: { type: 'string' } }, required: ['node_id'] }
		},
		{
			name: 'edit_flow',
			description: 'Edit flow name and description.',
			input_schema: { type: 'object', properties: { name: { type: 'string' }, description: { type: 'string' } } }
		},
		{
			name: 'validate_flow',
			description: 'Validate the chatbot flow.',
			input_schema: { type: 'object', properties: {} }
		},
		{
			name: 'get_flow_state',
			description: 'Get current flow state as JSON.',
			input_schema: { type: 'object', properties: {} }
		}
	];
}

export function executeTool(name: string, input: Record<string, unknown>): ToolResult {
	const store = useChatBuilderStore.getState();
	try {
		switch (name) {
			case 'add_node': {
				const type = input.type as ChatNodeType;
				if (!NODE_REGISTRY[type]) return { success: false, message: `Unknown type: ${type}` };
				const node = store.addNode(type);
				if (input.label) store.updateNode(node.id, { label: input.label as string });
				if (input.description) store.updateNode(node.id, { description: input.description as string });
				const cs = (input.config_json ?? input.config) as string | Record<string, unknown> | undefined;
				if (cs) {
					const obj = typeof cs === 'string' ? JSON.parse(cs) : cs;
					store.updateNode(node.id, { config: { ...node.config, ...obj } as any });
				}
				return { success: true, message: `Created ${type} "${input.label ?? node.label}" (${node.id})`, data: { node_id: node.id } };
			}
			case 'connect_nodes': {
				const src = input.source_id as string, tgt = input.target_id as string;
				if (!store.getNode(src)) return { success: false, message: `Node ${src} not found` };
				if (!store.getNode(tgt)) return { success: false, message: `Node ${tgt} not found` };
				const edge = store.addEdge(src, tgt, (input.type as ChatEdge['type']) ?? 'default', input.label as string, input.source_handle as string, input.target_handle as string);
				if (!edge) return { success: false, message: 'Connection exists or invalid' };
				return { success: true, message: `Connected ${src} → ${tgt}`, data: { edge_id: edge.id } };
			}
			case 'edit_node': {
				const id = input.node_id as string, node = store.getNode(id);
				if (!node) return { success: false, message: `Node ${id} not found` };
				const u: Record<string, unknown> = {};
				if (input.label) u.label = input.label;
				if (input.description) u.description = input.description;
				const cs = (input.config_json ?? input.config) as string | Record<string, unknown> | undefined;
				if (cs) { const obj = typeof cs === 'string' ? JSON.parse(cs) : cs; u.config = { ...node.config, ...obj }; }
				store.updateNode(id, u as any);
				return { success: true, message: `Updated "${node.label}"` };
			}
			case 'delete_node': {
				const id = input.node_id as string, node = store.getNode(id);
				if (!node) return { success: false, message: `Not found` };
				store.deleteNode(id); return { success: true, message: `Deleted "${node.label}"` };
			}
			case 'edit_flow': {
				const u: Record<string, unknown> = {};
				if (input.name) u.name = input.name;
				if (input.description) u.description = input.description;
				store.updateFlowMeta(u as any);
				return { success: true, message: 'Updated flow settings' };
			}
			case 'validate_flow': {
				const s = useChatBuilderStore.getState();
				const issues = useValidationStore.getState().validate(s.nodes, s.edges, s.flow);
				if (!issues.length) return { success: true, message: 'Flow is valid.' };
				return { success: true, message: issues.map((i) => `[${i.severity}] ${i.message}`).join('\n') };
			}
			case 'get_flow_state': {
				const s = useChatBuilderStore.getState();
				return { success: true, message: `${s.nodes.length} nodes, ${s.edges.length} edges`, data: { nodes: s.nodes, edges: s.edges } };
			}
			default: return { success: false, message: `Unknown tool: ${name}` };
		}
	} catch (err) { return { success: false, message: `Error: ${err instanceof Error ? err.message : String(err)}` }; }
}
