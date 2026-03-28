/**
 * Builder AI Chatbot — Streaming Provider
 *
 * Supports OpenAI-compatible APIs (default: Movan Azure proxy)
 * and Anthropic Messages API.
 */

import type {
	OAIMessage,
	OAITool,
	AnthropicMessage,
	AnthropicTool,
	StreamEvent,
	ProviderType
} from './types';

// ─── OpenAI-Compatible Provider ──────────────────────────

export async function* streamOpenAI(
	apiKey: string,
	baseUrl: string,
	model: string,
	messages: OAIMessage[],
	tools: OAITool[],
	maxTokens: number
): AsyncGenerator<StreamEvent> {
	const url = `${baseUrl.replace(/\/$/, '')}/chat/completions`;

	const response = await fetch(url, {
		method: 'POST',
		headers: {
			'Content-Type': 'application/json',
			Authorization: `Bearer ${apiKey}`
		},
		body: JSON.stringify({
			model,
			max_tokens: maxTokens,
			messages,
			tools: tools.length > 0 ? tools : undefined,
			tool_choice: tools.length > 0 ? 'auto' : undefined,
			parallel_tool_calls: tools.length > 0 ? false : undefined,
			stream: true
		})
	});

	if (!response.ok) {
		const body = await response.text();
		let errorMsg = `API error ${response.status}`;
		try {
			const parsed = JSON.parse(body);
			errorMsg = parsed?.error?.message ?? errorMsg;
		} catch {
			// use default
		}

		if (response.status === 401) {
			yield { type: 'error', message: 'Invalid API key. Please check your key in settings.' };
		} else if (response.status === 429) {
			yield { type: 'error', message: 'Rate limited. Please wait a moment and try again.' };
		} else {
			yield { type: 'error', message: errorMsg };
		}
		return;
	}

	const reader = response.body?.getReader();
	if (!reader) {
		yield { type: 'error', message: 'No response body' };
		return;
	}

	const decoder = new TextDecoder();
	let buffer = '';

	// Track active tool calls by index
	const activeToolCalls = new Map<number, { id: string; name: string; args: string }>();

	try {
		while (true) {
			const { done, value } = await reader.read();
			if (done) break;

			buffer += decoder.decode(value, { stream: true });
			const lines = buffer.split('\n');
			buffer = lines.pop() ?? '';

			for (const line of lines) {
				if (!line.startsWith('data: ')) continue;
				const data = line.slice(6).trim();
				if (data === '[DONE]') {
					// Finalize any pending tool calls
					for (const [, tc] of activeToolCalls) {
						let toolInput: Record<string, unknown> = {};
						try {
							toolInput = JSON.parse(tc.args);
						} catch {
							toolInput = { _raw: tc.args };
						}
						yield { type: 'tool_use_end', toolCallId: tc.id, toolInput };
					}
					activeToolCalls.clear();
					yield { type: 'message_stop' };
					return;
				}

				let chunk: any;
				try {
					chunk = JSON.parse(data);
				} catch {
					continue;
				}

				const delta = chunk.choices?.[0]?.delta;
				if (!delta) continue;

				// Text content
				if (delta.content) {
					yield { type: 'text_delta', text: delta.content };
				}

				// Tool calls
				if (delta.tool_calls) {
					for (const tc of delta.tool_calls) {
						const idx = tc.index ?? 0;

						if (tc.id) {
							// New tool call starting
							activeToolCalls.set(idx, {
								id: tc.id,
								name: tc.function?.name ?? '',
								args: tc.function?.arguments ?? ''
							});
							yield {
								type: 'tool_use_start',
								toolCallId: tc.id,
								toolName: tc.function?.name ?? ''
							};
						} else {
							// Continuation of existing tool call
							const existing = activeToolCalls.get(idx);
							if (existing) {
								if (tc.function?.name) existing.name = tc.function.name;
								if (tc.function?.arguments) {
									existing.args += tc.function.arguments;
									yield {
										type: 'tool_use_delta',
										toolCallId: existing.id,
										partialJson: tc.function.arguments
									};
								}
							}
						}
					}
				}

				// Check finish_reason
				const finishReason = chunk.choices?.[0]?.finish_reason;
				if (finishReason === 'tool_calls' || finishReason === 'stop') {
					// Finalize pending tool calls
					for (const [, tc] of activeToolCalls) {
						let toolInput: Record<string, unknown> = {};
						try {
							toolInput = JSON.parse(tc.args);
						} catch {
							toolInput = { _raw: tc.args };
						}
						yield { type: 'tool_use_end', toolCallId: tc.id, toolInput };
					}
					activeToolCalls.clear();

					if (finishReason === 'stop') {
						yield { type: 'message_stop' };
						return;
					}
				}
			}
		}
	} finally {
		reader.releaseLock();
	}

	yield { type: 'message_stop' };
}

// ─── Anthropic Provider (kept for compatibility) ─────────

export async function* streamAnthropic(
	apiKey: string,
	model: string,
	system: string,
	messages: AnthropicMessage[],
	tools: AnthropicTool[],
	maxTokens: number
): AsyncGenerator<StreamEvent> {
	const response = await fetch('https://api.anthropic.com/v1/messages', {
		method: 'POST',
		headers: {
			'Content-Type': 'application/json',
			'x-api-key': apiKey,
			'anthropic-version': '2023-06-01',
			'anthropic-dangerous-direct-browser-access': 'true'
		},
		body: JSON.stringify({
			model,
			max_tokens: maxTokens,
			system,
			messages,
			tools: tools.length > 0 ? tools : undefined,
			stream: true
		})
	});

	if (!response.ok) {
		const body = await response.text();
		let errorMsg = `API error ${response.status}`;
		try {
			errorMsg = JSON.parse(body)?.error?.message ?? errorMsg;
		} catch { /* */ }
		yield { type: 'error', message: errorMsg };
		return;
	}

	const reader = response.body?.getReader();
	if (!reader) {
		yield { type: 'error', message: 'No response body' };
		return;
	}

	const decoder = new TextDecoder();
	let buffer = '';
	let currentToolCallId = '';
	let jsonAccumulator = '';

	try {
		while (true) {
			const { done, value } = await reader.read();
			if (done) break;

			buffer += decoder.decode(value, { stream: true });
			const lines = buffer.split('\n');
			buffer = lines.pop() ?? '';

			for (const line of lines) {
				if (!line.startsWith('data: ')) continue;
				const data = line.slice(6).trim();
				if (data === '[DONE]') {
					yield { type: 'message_stop' };
					return;
				}

				let event: any;
				try {
					event = JSON.parse(data);
				} catch {
					continue;
				}

				switch (event.type) {
					case 'content_block_start':
						if (event.content_block?.type === 'tool_use') {
							currentToolCallId = event.content_block.id;
							jsonAccumulator = '';
							yield {
								type: 'tool_use_start',
								toolCallId: currentToolCallId,
								toolName: event.content_block.name
							};
						}
						break;

					case 'content_block_delta':
						if (event.delta?.type === 'text_delta') {
							yield { type: 'text_delta', text: event.delta.text };
						} else if (event.delta?.type === 'input_json_delta') {
							jsonAccumulator += event.delta.partial_json;
							yield {
								type: 'tool_use_delta',
								toolCallId: currentToolCallId,
								partialJson: event.delta.partial_json
							};
						}
						break;

					case 'content_block_stop':
						if (currentToolCallId && jsonAccumulator) {
							let toolInput: Record<string, unknown> = {};
							try {
								toolInput = JSON.parse(jsonAccumulator);
							} catch {
								toolInput = { _raw: jsonAccumulator };
							}
							yield { type: 'tool_use_end', toolCallId: currentToolCallId, toolInput };
							currentToolCallId = '';
							jsonAccumulator = '';
						}
						break;

					case 'message_stop':
						yield { type: 'message_stop' };
						return;

					case 'error':
						yield { type: 'error', message: event.error?.message ?? 'Unknown error' };
						return;
				}
			}
		}
	} finally {
		reader.releaseLock();
	}

	yield { type: 'message_stop' };
}
