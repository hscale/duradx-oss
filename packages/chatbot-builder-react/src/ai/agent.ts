import type { AgentConfig, AgentContext, OAIMessage, OAITool, ChatMessage } from './types';
import { SYSTEM_PROMPT } from './prompts';
import { getToolDefinitions, executeTool } from './tools';
import { streamOpenAI } from './provider';
import { useChatStore } from '../store/chat-store';
import { serializeToJson } from '../serialization/serializer';
import { useChatBuilderStore } from '../store/builder-store';
import { useValidationStore } from '../store/validation-store';

const MAX_TOOL_ROUNDS = 10;

function buildContextText(ctx: AgentContext): string {
	let s = `\n## Current Flow\nNodes: ${ctx.nodeCount}, Edges: ${ctx.edgeCount}\n`;
	if (ctx.nodeCount > 0) s += `\nFlow JSON:\n\`\`\`json\n${ctx.workflowJson}\n\`\`\`\n`;
	else s += `\nCanvas is empty.\n`;
	if (ctx.validationIssues.length > 0) { s += `\n## Issues\n`; ctx.validationIssues.forEach((i) => s += `- ${i}\n`); }
	return s;
}

function chatToOAI(messages: ChatMessage[], ctx: AgentContext): OAIMessage[] {
	const r: OAIMessage[] = [{ role: 'system', content: SYSTEM_PROMPT }];
	for (const m of messages) {
		if (m.role === 'user') {
			const first = !r.some((x) => x.role === 'user');
			r.push({ role: 'user', content: first ? buildContextText(ctx) + '\n\n' + m.content : m.content });
		} else if (m.role === 'assistant') {
			if (m.toolCalls?.length) {
				r.push({ role: 'assistant', content: m.content || null, tool_calls: m.toolCalls.map((tc) => ({ id: tc.id, type: 'function' as const, function: { name: tc.name, arguments: JSON.stringify(tc.input) } })) });
				for (const tc of m.toolCalls) { if (tc.result) r.push({ role: 'tool', content: tc.result, tool_call_id: tc.id }); }
			} else { r.push({ role: 'assistant', content: m.content }); }
		}
	}
	return r;
}

function toOAITools(defs: ReturnType<typeof getToolDefinitions>): OAITool[] {
	return defs.map((t) => {
		const schema = { ...t.input_schema } as Record<string, any>;
		schema.required = Object.keys(schema.properties ?? {});
		schema.additionalProperties = false;
		return { type: 'function' as const, function: { name: t.name, description: t.description, parameters: schema, strict: true } };
	});
}

export function buildAgentContext(): AgentContext {
	const s = useChatBuilderStore.getState();
	const v = useValidationStore.getState();
	return {
		workflowJson: s.nodes.length > 0 ? serializeToJson(s) : '{}',
		validationIssues: v.issues.map((i) => `[${i.severity}] ${i.message}${i.nodeId ? ` (${i.nodeId})` : ''}`),
		nodeCount: s.nodes.length, edgeCount: s.edges.length
	};
}

export async function runAgent(userMessage: string, ctx: AgentContext, config: AgentConfig): Promise<void> {
	const chat = useChatStore.getState();
	chat.addMessage('user', userMessage);
	chat.addMessage('assistant', '');
	chat.setStreaming(true);

	const tools = toOAITools(getToolDefinitions());
	let rounds = 0;

	try {
		while (rounds < MAX_TOOL_ROUNDS) {
			rounds++;
			let hasTools = false;
			const pending = new Map<string, { name: string; input: Record<string, unknown> }>();
			const msgs = useChatStore.getState().messages;

			for await (const ev of streamOpenAI(config.apiKey, config.baseUrl, config.model, chatToOAI(msgs, ctx), tools, config.maxTokens)) {
				const cs = useChatStore.getState();
				switch (ev.type) {
					case 'text_delta': cs.appendToLastAssistantMessage(ev.text); break;
					case 'tool_use_start':
						hasTools = true;
						pending.set(ev.toolCallId, { name: ev.toolName, input: {} });
						cs.addToolCallToLastMessage({ id: ev.toolCallId, name: ev.toolName, input: {}, status: 'pending' });
						break;
					case 'tool_use_end': {
						const tc = pending.get(ev.toolCallId);
						if (tc) {
							tc.input = ev.toolInput;
							cs.updateToolCallStatus(ev.toolCallId, 'running');
							const res = executeTool(tc.name, ev.toolInput);
							cs.updateToolCallStatus(ev.toolCallId, res.success ? 'done' : 'error', res.message);
							const last = useChatStore.getState().messages;
							const l = last[last.length - 1];
							if (l?.toolCalls) (l as any).toolCalls = l.toolCalls.map((c) => c.id === ev.toolCallId ? { ...c, input: ev.toolInput, result: res.message } : c);
						}
						break;
					}
					case 'error': cs.setError(ev.message); return;
					case 'message_stop': break;
				}
			}
			if (!hasTools) break;
		}
	} catch (err) {
		useChatStore.getState().setError(err instanceof Error ? err.message : 'Error');
	} finally {
		useChatStore.getState().setStreaming(false);
	}
}
