/**
 * Builder AI Chatbot — Chat Store
 */

import type { ChatMessage, ToolCallInfo } from '../ai/types';
import { DEFAULT_API_KEY } from '../ai/types';

const API_KEY_STORAGE_KEY = 'duradx-builder-ai-key';

function createChatStore() {
	let messages = $state<ChatMessage[]>([]);
	let isStreaming = $state(false);
	let error = $state<string | null>(null);
	let apiKey = $state(loadApiKey());

	function loadApiKey(): string {
		if (typeof window === 'undefined') return DEFAULT_API_KEY;
		return localStorage.getItem(API_KEY_STORAGE_KEY) ?? DEFAULT_API_KEY;
	}

	function setApiKey(key: string): void {
		apiKey = key;
		if (typeof window !== 'undefined') {
			if (key) {
				localStorage.setItem(API_KEY_STORAGE_KEY, key);
			} else {
				localStorage.removeItem(API_KEY_STORAGE_KEY);
			}
		}
	}

	function addMessage(role: 'user' | 'assistant', content: string): ChatMessage {
		const msg: ChatMessage = {
			id: `msg_${crypto.randomUUID().slice(0, 8)}`,
			role,
			content,
			timestamp: Date.now()
		};
		messages = [...messages, msg];
		error = null;
		return msg;
	}

	function updateLastAssistantMessage(content: string): void {
		const last = messages[messages.length - 1];
		if (last?.role === 'assistant') {
			messages = [...messages.slice(0, -1), { ...last, content }];
		}
	}

	function appendToLastAssistantMessage(delta: string): void {
		const last = messages[messages.length - 1];
		if (last?.role === 'assistant') {
			messages = [...messages.slice(0, -1), { ...last, content: last.content + delta }];
		}
	}

	function addToolCallToLastMessage(toolCall: ToolCallInfo): void {
		const last = messages[messages.length - 1];
		if (last?.role === 'assistant') {
			const existing = last.toolCalls ?? [];
			messages = [
				...messages.slice(0, -1),
				{ ...last, toolCalls: [...existing, toolCall] }
			];
		}
	}

	function updateToolCallStatus(
		toolCallId: string,
		status: ToolCallInfo['status'],
		result?: string
	): void {
		const last = messages[messages.length - 1];
		if (last?.role === 'assistant' && last.toolCalls) {
			const updatedCalls = last.toolCalls.map((tc) =>
				tc.id === toolCallId ? { ...tc, status, result: result ?? tc.result } : tc
			);
			messages = [...messages.slice(0, -1), { ...last, toolCalls: updatedCalls }];
		}
	}

	function setStreaming(streaming: boolean): void {
		isStreaming = streaming;
	}

	function setError(err: string | null): void {
		error = err;
		isStreaming = false;
	}

	function clearMessages(): void {
		messages = [];
		error = null;
		isStreaming = false;
	}

	return {
		get messages() {
			return messages;
		},
		get isStreaming() {
			return isStreaming;
		},
		get error() {
			return error;
		},
		get apiKey() {
			return apiKey;
		},
		get hasApiKey() {
			return apiKey.length > 0;
		},
		get maskedApiKey() {
			if (apiKey.length < 8) return '****';
			return '****' + apiKey.slice(-4);
		},
		setApiKey,
		addMessage,
		updateLastAssistantMessage,
		appendToLastAssistantMessage,
		addToolCallToLastMessage,
		updateToolCallStatus,
		setStreaming,
		setError,
		clearMessages
	};
}

export const chatStore = createChatStore();
