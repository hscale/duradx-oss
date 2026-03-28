/**
 * Builder AI Chatbot — Tool Definitions
 *
 * Maps Anthropic tool schemas to builderStore methods.
 */

import type { AnthropicTool, ToolResult } from './types';
import type { StepType, BuilderEdge } from '../types';
import { builderStore } from '../store/builder-store.svelte';
import { validationStore } from '../store/validation-store.svelte';
import { serializeToJson } from '../serialization/serializer';
import { STEP_TYPE_REGISTRY } from '../constants';

const STEP_TYPES = Object.keys(STEP_TYPE_REGISTRY).join(', ');

export function getToolDefinitions(): AnthropicTool[] {
	return [
		{
			name: 'add_node',
			description:
				'Add a new step/node to the workflow canvas. Returns the created node ID. Use this to create workflow steps.',
			input_schema: {
				type: 'object',
				properties: {
					type: {
						type: 'string',
						description: `Step type. One of: ${STEP_TYPES}`,
						enum: Object.keys(STEP_TYPE_REGISTRY)
					},
					label: {
						type: 'string',
						description: 'Display label for the step (e.g. "Process Payment")'
					},
					description: {
						type: 'string',
						description: 'Optional description of what this step does'
					},
					config_json: {
						type: 'string',
						description:
							'REQUIRED. JSON string of step config. activity: {"functionName":"x","taskQueue":"default"}. httpCall: {"method":"POST","url":"https://..."}. condition: {"expression":"x === true"}. wait: {"duration":"PT30S"}. signal: {"signalName":"x","direction":"receive"}. childWorkflow: {"workflowName":"x"}. transform: {"expression":"x"}. notify: {"channel":"email","target":"x@y.com","message":"hello"}. validate: {"schema":"{}","input":"x"}.'
					}
				},
				required: ['type', 'label', 'config_json']
			}
		},
		{
			name: 'connect_nodes',
			description:
				'Create a connection/edge between two nodes. Source is the node the edge comes from, target is where it goes to.',
			input_schema: {
				type: 'object',
				properties: {
					source_id: {
						type: 'string',
						description: 'ID of the source node'
					},
					target_id: {
						type: 'string',
						description: 'ID of the target node'
					},
					label: {
						type: 'string',
						description: 'Optional label for the edge (e.g. "true", "false", "on error")'
					},
					type: {
						type: 'string',
						enum: ['default', 'conditional', 'error'],
						description: 'Edge type. Use "conditional" for branching, "error" for error paths.'
					}
				},
				required: ['source_id', 'target_id']
			}
		},
		{
			name: 'edit_node',
			description: 'Modify an existing node\'s label, description, or configuration.',
			input_schema: {
				type: 'object',
				properties: {
					node_id: {
						type: 'string',
						description: 'ID of the node to edit'
					},
					label: {
						type: 'string',
						description: 'New label for the node'
					},
					description: {
						type: 'string',
						description: 'New description'
					},
					config_json: {
						type: 'string',
						description: 'Updated configuration as JSON string (merged with existing config)'
					}
				},
				required: ['node_id']
			}
		},
		{
			name: 'delete_node',
			description:
				'Delete a node and all its connections from the workflow.',
			input_schema: {
				type: 'object',
				properties: {
					node_id: {
						type: 'string',
						description: 'ID of the node to delete'
					}
				},
				required: ['node_id']
			}
		},
		{
			name: 'edit_workflow',
			description: 'Edit workflow-level settings like name, description, queue, or priority.',
			input_schema: {
				type: 'object',
				properties: {
					name: { type: 'string', description: 'Workflow name' },
					description: { type: 'string', description: 'Workflow description' },
					queue: { type: 'string', description: 'Queue name' },
					priority: { type: 'number', description: 'Priority (0-100)' }
				}
			}
		},
		{
			name: 'validate_workflow',
			description:
				'Run validation on the current workflow. Returns a list of errors and warnings.',
			input_schema: {
				type: 'object',
				properties: {}
			}
		},
		{
			name: 'get_workflow_state',
			description:
				'Get the current workflow state as JSON. Use this to understand the existing workflow before making changes.',
			input_schema: {
				type: 'object',
				properties: {}
			}
		}
	];
}

export function executeTool(name: string, input: Record<string, unknown>): ToolResult {
	try {
		switch (name) {
			case 'add_node': {
				const type = input.type as StepType;
				if (!STEP_TYPE_REGISTRY[type]) {
					return { success: false, message: `Unknown step type: ${type}` };
				}
				const node = builderStore.addNode(type);
				if (input.label) builderStore.updateNode(node.id, { label: input.label as string });
				if (input.description)
					builderStore.updateNode(node.id, { description: input.description as string });
				const configStr = (input.config_json ?? input.config) as string | Record<string, unknown> | undefined;
				if (configStr) {
					const configObj = typeof configStr === 'string' ? JSON.parse(configStr) : configStr;
					const merged = { ...node.config, ...configObj };
					builderStore.updateNode(node.id, { config: merged as any });
				}
				return {
					success: true,
					message: `Created ${type} node "${input.label ?? node.label}" with id ${node.id}`,
					data: { node_id: node.id, type, label: input.label ?? node.label }
				};
			}

			case 'connect_nodes': {
				const source = input.source_id as string;
				const target = input.target_id as string;
				const edgeType = (input.type as BuilderEdge['type']) ?? 'default';
				const label = input.label as string | undefined;

				if (!builderStore.getNode(source)) {
					return { success: false, message: `Source node ${source} not found` };
				}
				if (!builderStore.getNode(target)) {
					return { success: false, message: `Target node ${target} not found` };
				}

				const edge = builderStore.addEdge(source, target, edgeType, label);
				if (!edge) {
					return {
						success: false,
						message: `Connection already exists or is invalid (${source} → ${target})`
					};
				}
				return {
					success: true,
					message: `Connected ${source} → ${target}${label ? ` (${label})` : ''}`,
					data: { edge_id: edge.id }
				};
			}

			case 'edit_node': {
				const nodeId = input.node_id as string;
				const node = builderStore.getNode(nodeId);
				if (!node) {
					return { success: false, message: `Node ${nodeId} not found` };
				}

				const updates: Record<string, unknown> = {};
				if (input.label) updates.label = input.label;
				if (input.description) updates.description = input.description;
				const editConfigStr = (input.config_json ?? input.config) as string | Record<string, unknown> | undefined;
				if (editConfigStr) {
					const configObj = typeof editConfigStr === 'string' ? JSON.parse(editConfigStr) : editConfigStr;
					updates.config = { ...node.config, ...configObj };
				}

				builderStore.updateNode(nodeId, updates as any);
				return {
					success: true,
					message: `Updated node "${node.label}" (${nodeId})`,
					data: { node_id: nodeId, updates: Object.keys(updates) }
				};
			}

			case 'delete_node': {
				const nodeId = input.node_id as string;
				const node = builderStore.getNode(nodeId);
				if (!node) {
					return { success: false, message: `Node ${nodeId} not found` };
				}
				const label = node.label;
				builderStore.deleteNode(nodeId);
				return {
					success: true,
					message: `Deleted node "${label}" (${nodeId})`
				};
			}

			case 'edit_workflow': {
				const updates: Record<string, unknown> = {};
				if (input.name) updates.name = input.name;
				if (input.description) updates.description = input.description;
				if (input.queue) updates.queueName = input.queue;
				if (input.priority !== undefined) updates.priority = input.priority;

				builderStore.updateWorkflowMeta(updates as any);
				return {
					success: true,
					message: `Updated workflow settings: ${Object.keys(updates).join(', ')}`
				};
			}

			case 'validate_workflow': {
				const issues = validationStore.validate(
					builderStore.nodes,
					builderStore.edges,
					builderStore.workflow
				);
				if (issues.length === 0) {
					return { success: true, message: 'Workflow is valid — no issues found.' };
				}
				const summary = issues
					.map((i) => `[${i.severity}] ${i.message}${i.nodeId ? ` (node: ${i.nodeId})` : ''}`)
					.join('\n');
				return {
					success: true,
					message: `Found ${issues.length} issue(s):\n${summary}`,
					data: { issues: issues.map((i) => ({ severity: i.severity, message: i.message, nodeId: i.nodeId })) }
				};
			}

			case 'get_workflow_state': {
				const json = serializeToJson(builderStore.state);
				return {
					success: true,
					message: `Current workflow: ${builderStore.nodes.length} nodes, ${builderStore.edges.length} edges`,
					data: { workflow: JSON.parse(json) }
				};
			}

			default:
				return { success: false, message: `Unknown tool: ${name}` };
		}
	} catch (err) {
		return {
			success: false,
			message: `Tool execution error: ${err instanceof Error ? err.message : String(err)}`
		};
	}
}
