import type { AnthropicTool, ToolResult } from './types';
import type { NodeType, BuilderEdge } from '../types';
import { useBuilderStore } from '../store/builder-store';
import { useValidationStore } from '../store/validation-store';
import { NODE_TYPE_REGISTRY } from '../constants';

const STEP_TYPES = Object.keys(NODE_TYPE_REGISTRY).join(', ');

export function getToolDefinitions(): AnthropicTool[] {
	return [
		{
			name: 'add_node',
			description: 'Add a new step/node to the workflow canvas. Returns the created node ID.',
			input_schema: {
				type: 'object',
				properties: {
					type: { type: 'string', description: `Step type. One of: ${STEP_TYPES}`, enum: Object.keys(NODE_TYPE_REGISTRY) },
					label: { type: 'string', description: 'Display label for the step' },
					description: { type: 'string', description: 'Optional description' },
					config_json: { type: 'string', description: 'REQUIRED. JSON string of step config.' }
				},
				required: ['type', 'label', 'config_json']
			}
		},
		{
			name: 'connect_nodes',
			description: 'Create a connection/edge between two nodes.',
			input_schema: {
				type: 'object',
				properties: {
					source_id: { type: 'string', description: 'ID of the source node' },
					target_id: { type: 'string', description: 'ID of the target node' },
					label: { type: 'string', description: 'Optional label for the edge' },
					type: { type: 'string', enum: ['default', 'conditional', 'error'], description: 'Edge type' }
				},
				required: ['source_id', 'target_id']
			}
		},
		{
			name: 'edit_node',
			description: "Modify an existing node's label, description, or configuration.",
			input_schema: {
				type: 'object',
				properties: {
					node_id: { type: 'string', description: 'ID of the node to edit' },
					label: { type: 'string', description: 'New label' },
					description: { type: 'string', description: 'New description' },
					config_json: { type: 'string', description: 'Updated config as JSON string (merged)' }
				},
				required: ['node_id']
			}
		},
		{
			name: 'delete_node',
			description: 'Delete a node and all its connections.',
			input_schema: { type: 'object', properties: { node_id: { type: 'string', description: 'ID of the node' } }, required: ['node_id'] }
		},
		{
			name: 'edit_workflow',
			description: 'Edit workflow-level settings.',
			input_schema: {
				type: 'object',
				properties: {
					name: { type: 'string' }, description: { type: 'string' },
					queue: { type: 'string' }, priority: { type: 'number' }
				}
			}
		},
		{
			name: 'validate_workflow',
			description: 'Run validation on the current workflow.',
			input_schema: { type: 'object', properties: {} }
		},
		{
			name: 'get_workflow_state',
			description: 'Get the current workflow state as JSON.',
			input_schema: { type: 'object', properties: {} }
		}
	];
}

export function executeTool(name: string, input: Record<string, unknown>): ToolResult {
	const store = useBuilderStore.getState();
	try {
		switch (name) {
			case 'add_node': {
				const type = input.type as NodeType;
				if (!NODE_TYPE_REGISTRY[type]) return { success: false, message: `Unknown node type: ${type}` };
				const node = store.addNode(type);
				if (input.label) store.updateNode(node.id, { label: input.label as string });
				if (input.description) store.updateNode(node.id, { description: input.description as string });
				const configStr = (input.config_json ?? input.config) as string | Record<string, unknown> | undefined;
				if (configStr) {
					const configObj = typeof configStr === 'string' ? JSON.parse(configStr) : configStr;
					store.updateNode(node.id, { config: { ...node.config, ...configObj } as any });
				}
				return { success: true, message: `Created ${type} node "${input.label ?? node.label}" with id ${node.id}`, data: { node_id: node.id } };
			}
			case 'connect_nodes': {
				const source = input.source_id as string;
				const target = input.target_id as string;
				if (!store.getNode(source)) return { success: false, message: `Source node ${source} not found` };
				if (!store.getNode(target)) return { success: false, message: `Target node ${target} not found` };
				const edge = store.addEdge(source, target, (input.type as BuilderEdge['type']) ?? 'default', input.label as string | undefined);
				if (!edge) return { success: false, message: `Connection already exists or invalid` };
				return { success: true, message: `Connected ${source} → ${target}`, data: { edge_id: edge.id } };
			}
			case 'edit_node': {
				const nodeId = input.node_id as string;
				const node = store.getNode(nodeId);
				if (!node) return { success: false, message: `Node ${nodeId} not found` };
				const updates: Record<string, unknown> = {};
				if (input.label) updates.label = input.label;
				if (input.description) updates.description = input.description;
				const editConfigStr = (input.config_json ?? input.config) as string | Record<string, unknown> | undefined;
				if (editConfigStr) {
					const configObj = typeof editConfigStr === 'string' ? JSON.parse(editConfigStr) : editConfigStr;
					updates.config = { ...node.config, ...configObj };
				}
				store.updateNode(nodeId, updates as any);
				return { success: true, message: `Updated node "${node.label}"` };
			}
			case 'delete_node': {
				const nodeId = input.node_id as string;
				const node = store.getNode(nodeId);
				if (!node) return { success: false, message: `Node ${nodeId} not found` };
				store.deleteNode(nodeId);
				return { success: true, message: `Deleted "${node.label}"` };
			}
			case 'edit_workflow': {
				const updates: Record<string, unknown> = {};
				if (input.name) updates.name = input.name;
				if (input.description) updates.description = input.description;
				if (input.queue) updates.queueName = input.queue;
				if (input.priority !== undefined) updates.priority = input.priority;
				store.updateWorkflowMeta(updates as any);
				return { success: true, message: `Updated workflow settings` };
			}
			case 'validate_workflow': {
				const s = useBuilderStore.getState();
				const issues = useValidationStore.getState().validate(s.nodes, s.edges, s.workflow);
				if (issues.length === 0) return { success: true, message: 'Workflow is valid.' };
				const summary = issues.map((i) => `[${i.severity}] ${i.message}`).join('\n');
				return { success: true, message: `Found ${issues.length} issue(s):\n${summary}` };
			}
			case 'get_workflow_state': {
				const s = useBuilderStore.getState();
				const json = JSON.parse(JSON.stringify({ nodes: s.nodes, edges: s.edges, workflow: s.workflow }));
				return { success: true, message: `${s.nodes.length} nodes, ${s.edges.length} edges`, data: { workflow: json } };
			}
			default:
				return { success: false, message: `Unknown tool: ${name}` };
		}
	} catch (err) {
		return { success: false, message: `Tool error: ${err instanceof Error ? err.message : String(err)}` };
	}
}
