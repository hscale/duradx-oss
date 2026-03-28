import type { AgentConfig, AgentContext, OAIMessage, OAITool, ChatMessage } from './types';
import { getSystemPrompt } from './prompts';
import { getToolDefinitions, executeTool } from './tools';
import { streamOpenAI } from './provider';
import { useChatStore } from '../store/chat-store';
import { serializeToJson } from '../serialization/serializer';
import { useBuilderStore } from '../store/builder-store';
import { useValidationStore } from '../store/validation-store';

const MAX_TOOL_ROUNDS = 10;

function buildContextText(context: AgentContext): string {
	let ctx = `\n## Current Workflow State\nNodes: ${context.nodeCount}, Edges: ${context.edgeCount}\n`;
	if (context.nodeCount > 0) ctx += `\nWorkflow JSON:\n\`\`\`json\n${context.workflowJson}\n\`\`\`\n`;
	else ctx += `\nThe canvas is empty.\n`;
	if (context.validationIssues.length > 0) {
		ctx += `\n## Validation Issues\n`;
		context.validationIssues.forEach((i) => (ctx += `- ${i}\n`));
	}
	return ctx;
}

function chatToOAIMessages(messages: ChatMessage[], context: AgentContext): OAIMessage[] {
	const result: OAIMessage[] = [{ role: 'system', content: getSystemPrompt() }];
	for (const msg of messages) {
		if (msg.role === 'user') {
			const isFirst = !result.some((m) => m.role === 'user');
			result.push({ role: 'user', content: isFirst ? buildContextText(context) + '\n\n' + msg.content : msg.content });
		} else if (msg.role === 'assistant') {
			if (msg.toolCalls?.length) {
				result.push({
					role: 'assistant', content: msg.content || null,
					tool_calls: msg.toolCalls.map((tc) => ({ id: tc.id, type: 'function' as const, function: { name: tc.name, arguments: JSON.stringify(tc.input) } }))
				});
				for (const tc of msg.toolCalls) {
					if (tc.result) result.push({ role: 'tool', content: tc.result, tool_call_id: tc.id });
				}
			} else {
				result.push({ role: 'assistant', content: msg.content });
			}
		}
	}
	return result;
}

function toolDefsToOAI(toolDefs: ReturnType<typeof getToolDefinitions>): OAITool[] {
	return toolDefs.map((t) => {
		const schema = { ...t.input_schema } as Record<string, any>;
		schema.required = Object.keys(schema.properties ?? {});
		schema.additionalProperties = false;
		return { type: 'function' as const, function: { name: t.name, description: t.description, parameters: schema, strict: true } };
	});
}

export function buildAgentContext(): AgentContext {
	const s = useBuilderStore.getState();
	const v = useValidationStore.getState();
	return {
		workflowJson: s.nodes.length > 0 ? serializeToJson(s) : '{}',
		validationIssues: v.issues.map((i) => `[${i.severity}] ${i.message}${i.nodeId ? ` (${i.nodeId})` : ''}`),
		nodeCount: s.nodes.length,
		edgeCount: s.edges.length
	};
}

export async function runAgent(userMessage: string, context: AgentContext, config: AgentConfig): Promise<void> {
	const chat = useChatStore.getState();
	chat.addMessage('user', userMessage);
	chat.addMessage('assistant', '');
	chat.setStreaming(true);

	const toolDefs = getToolDefinitions();
	const oaiTools = toolDefsToOAI(toolDefs);
	let roundCount = 0;

	try {
		while (roundCount < MAX_TOOL_ROUNDS) {
			roundCount++;
			let hasToolUse = false;
			const pending = new Map<string, { name: string; input: Record<string, unknown> }>();
			const messages = useChatStore.getState().messages;

			for await (const event of streamOpenAI(config.apiKey, config.baseUrl, config.model, chatToOAIMessages(messages, context), oaiTools, config.maxTokens)) {
				const cs = useChatStore.getState();
				switch (event.type) {
					case 'text_delta': cs.appendToLastAssistantMessage(event.text); break;
					case 'tool_use_start':
						hasToolUse = true;
						pending.set(event.toolCallId, { name: event.toolName, input: {} });
						cs.addToolCallToLastMessage({ id: event.toolCallId, name: event.toolName, input: {}, status: 'pending' });
						break;
					case 'tool_use_end': {
						const tc = pending.get(event.toolCallId);
						if (tc) {
							tc.input = event.toolInput;
							cs.updateToolCallStatus(event.toolCallId, 'running');
							const result = executeTool(tc.name, event.toolInput);
							cs.updateToolCallStatus(event.toolCallId, result.success ? 'done' : 'error', result.message);
							const lastMsg = useChatStore.getState().messages;
							const last = lastMsg[lastMsg.length - 1];
							if (last?.toolCalls) {
								const updated = last.toolCalls.map((c) => c.id === event.toolCallId ? { ...c, input: event.toolInput, result: result.message } : c);
								(last as any).toolCalls = updated;
							}
						}
						break;
					}
					case 'error': cs.setError(event.message); return;
					case 'message_stop': break;
				}
			}
			if (!hasToolUse) break;
		}
	} catch (err) {
		useChatStore.getState().setError(err instanceof Error ? err.message : 'Unexpected error');
	} finally {
		useChatStore.getState().setStreaming(false);
	}
}
