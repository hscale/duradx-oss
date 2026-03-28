/**
 * Builder AI Chatbot — Agent Orchestrator
 *
 * Runs the conversation loop:
 * 1. Build prompt with context + history
 * 2. Stream from LLM API (OpenAI-compatible or Anthropic)
 * 3. Dispatch tool calls to builderStore
 * 4. Feed tool results back to LLM for continuation
 */

import type {
	AgentConfig,
	AgentContext,
	OAIMessage,
	OAITool,
	ChatMessage
} from './types';
import { SYSTEM_PROMPT } from './prompts';
import { getToolDefinitions, executeTool } from './tools';
import { streamOpenAI, streamAnthropic } from './provider';
import { chatStore } from '../store/chat-store.svelte';
import type { AnthropicTool, AnthropicMessage, AnthropicContentBlock } from './types';

const MAX_TOOL_ROUNDS = 10;

// ─── OpenAI message formatting ───────────────────────────

function buildContextText(context: AgentContext): string {
	let ctx = `\n## Current Workflow State\n`;
	ctx += `Nodes: ${context.nodeCount}, Edges: ${context.edgeCount}\n`;

	if (context.nodeCount > 0) {
		ctx += `\nWorkflow JSON:\n\`\`\`json\n${context.workflowJson}\n\`\`\`\n`;
	} else {
		ctx += `\nThe canvas is empty — no nodes or edges yet.\n`;
	}

	if (context.validationIssues.length > 0) {
		ctx += `\n## Validation Issues\n`;
		for (const issue of context.validationIssues) {
			ctx += `- ${issue}\n`;
		}
	}

	return ctx;
}

function chatToOAIMessages(
	messages: ChatMessage[],
	context: AgentContext
): OAIMessage[] {
	const result: OAIMessage[] = [
		{ role: 'system', content: SYSTEM_PROMPT }
	];

	for (let i = 0; i < messages.length; i++) {
		const msg = messages[i];

		if (msg.role === 'user') {
			// First user message gets context prepended
			const isFirst = !result.some((m) => m.role === 'user');
			result.push({
				role: 'user',
				content: isFirst ? buildContextText(context) + '\n\n' + msg.content : msg.content
			});
		} else if (msg.role === 'assistant') {
			// Assistant message with possible tool calls
			if (msg.toolCalls && msg.toolCalls.length > 0) {
				result.push({
					role: 'assistant',
					content: msg.content || null,
					tool_calls: msg.toolCalls.map((tc) => ({
						id: tc.id,
						type: 'function' as const,
						function: {
							name: tc.name,
							arguments: JSON.stringify(tc.input)
						}
					}))
				});

				// Add tool results
				for (const tc of msg.toolCalls) {
					if (tc.result) {
						result.push({
							role: 'tool',
							content: tc.result,
							tool_call_id: tc.id
						});
					}
				}
			} else {
				result.push({
					role: 'assistant',
					content: msg.content
				});
			}
		}
	}

	return result;
}

function toolDefsToOAI(toolDefs: ReturnType<typeof getToolDefinitions>): OAITool[] {
	return toolDefs.map((t) => {
		// For strict mode: all properties must be required, additionalProperties: false
		const schema = { ...t.input_schema } as Record<string, any>;
		const props = schema.properties ?? {};
		schema.required = Object.keys(props);
		schema.additionalProperties = false;

		return {
			type: 'function' as const,
			function: {
				name: t.name,
				description: t.description,
				parameters: schema,
				strict: true
			}
		};
	});
}

// ─── Anthropic message formatting ────────────────────────

function chatToAnthropicMessages(
	messages: ChatMessage[],
	context: AgentContext
): AnthropicMessage[] {
	const result: AnthropicMessage[] = [];

	for (const msg of messages) {
		if (msg.role === 'user') {
			const isFirst = result.length === 0;
			result.push({
				role: 'user',
				content: isFirst ? buildContextText(context) + '\n\n' + msg.content : msg.content
			});
		} else if (msg.role === 'assistant') {
			const blocks: AnthropicContentBlock[] = [];
			if (msg.content) blocks.push({ type: 'text', text: msg.content });
			if (msg.toolCalls) {
				for (const tc of msg.toolCalls) {
					blocks.push({ type: 'tool_use', id: tc.id, name: tc.name, input: tc.input });
				}
			}
			if (blocks.length > 0) result.push({ role: 'assistant', content: blocks });

			if (msg.toolCalls) {
				const toolResults: AnthropicContentBlock[] = msg.toolCalls
					.filter((tc) => tc.result)
					.map((tc) => ({ type: 'tool_result' as const, tool_use_id: tc.id, content: tc.result! }));
				if (toolResults.length > 0) result.push({ role: 'user', content: toolResults });
			}
		}
	}

	return result;
}

// ─── Main Agent Loop ─────────────────────────────────────

export async function runAgent(
	userMessage: string,
	context: AgentContext,
	config: AgentConfig
): Promise<void> {
	chatStore.addMessage('user', userMessage);
	chatStore.addMessage('assistant', '');
	chatStore.setStreaming(true);

	const toolDefs = getToolDefinitions();
	let roundCount = 0;

	try {
		while (roundCount < MAX_TOOL_ROUNDS) {
			roundCount++;

			let hasToolUse = false;
			const pendingToolCalls = new Map<string, { name: string; input: Record<string, unknown> }>();

			// Choose provider
			const stream =
				config.provider === 'anthropic'
					? streamAnthropic(
							config.apiKey,
							config.model,
							SYSTEM_PROMPT,
							chatToAnthropicMessages(chatStore.messages, context),
							toolDefs as AnthropicTool[],
							config.maxTokens
						)
					: streamOpenAI(
							config.apiKey,
							config.baseUrl,
							config.model,
							chatToOAIMessages(chatStore.messages, context),
							toolDefsToOAI(toolDefs),
							config.maxTokens
						);

			for await (const event of stream) {
				switch (event.type) {
					case 'text_delta':
						chatStore.appendToLastAssistantMessage(event.text);
						break;

					case 'tool_use_start':
						hasToolUse = true;
						pendingToolCalls.set(event.toolCallId, { name: event.toolName, input: {} });
						chatStore.addToolCallToLastMessage({
							id: event.toolCallId,
							name: event.toolName,
							input: {},
							status: 'pending'
						});
						break;

					case 'tool_use_end': {
						const tc = pendingToolCalls.get(event.toolCallId);
						if (tc) {
							tc.input = event.toolInput;
							chatStore.updateToolCallStatus(event.toolCallId, 'running');
							const result = executeTool(tc.name, event.toolInput);
							chatStore.updateToolCallStatus(
								event.toolCallId,
								result.success ? 'done' : 'error',
								result.message
							);

							// Update tool call data in the message for context
							const lastMsg = chatStore.messages[chatStore.messages.length - 1];
							if (lastMsg?.toolCalls) {
								const updatedCalls = lastMsg.toolCalls.map((c) =>
									c.id === event.toolCallId
										? { ...c, input: event.toolInput, result: result.message }
										: c
								);
								(lastMsg as any).toolCalls = updatedCalls;
							}
						}
						break;
					}

					case 'error':
						chatStore.setError(event.message);
						return;

					case 'message_stop':
						break;
				}
			}

			if (!hasToolUse) break;
		}
	} catch (err) {
		chatStore.setError(err instanceof Error ? err.message : 'An unexpected error occurred');
	} finally {
		chatStore.setStreaming(false);
	}
}
