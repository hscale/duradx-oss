import { create } from 'zustand';
import type { ChatMessage, ToolCallInfo } from '../ai/types';
import { DEFAULT_API_KEY } from '../ai/types';

const API_KEY_STORAGE_KEY = 'clipai_ai_key';
const LEGACY_KEYS = ['duradx-builder-ai-key', 'cav_agent_ai_key'];

function loadApiKey(): string {
	if (typeof window === 'undefined') return DEFAULT_API_KEY;
	// Check unified key first, then legacy keys
	const key = localStorage.getItem(API_KEY_STORAGE_KEY);
	if (key) return key;
	for (const legacyKey of LEGACY_KEYS) {
		const v = localStorage.getItem(legacyKey);
		if (v) { localStorage.setItem(API_KEY_STORAGE_KEY, v); return v; }
	}
	return DEFAULT_API_KEY;
}

interface ChatState {
	messages: ChatMessage[];
	isStreaming: boolean;
	error: string | null;
	apiKey: string;
	hasApiKey: boolean;
	maskedApiKey: string;
	setApiKey: (key: string) => void;
	addMessage: (role: 'user' | 'assistant', content: string) => ChatMessage;
	updateLastAssistantMessage: (content: string) => void;
	appendToLastAssistantMessage: (delta: string) => void;
	addToolCallToLastMessage: (toolCall: ToolCallInfo) => void;
	updateToolCallStatus: (toolCallId: string, status: ToolCallInfo['status'], result?: string) => void;
	setStreaming: (streaming: boolean) => void;
	setError: (err: string | null) => void;
	clearMessages: () => void;
}

export const useChatStore = create<ChatState>((set, get) => ({
	messages: [],
	isStreaming: false,
	error: null,
	apiKey: loadApiKey(),
	hasApiKey: loadApiKey().length > 0,
	maskedApiKey: loadApiKey().length < 8 ? '****' : '****' + loadApiKey().slice(-4),

	setApiKey: (key) => {
		if (typeof window !== 'undefined') {
			if (key) localStorage.setItem(API_KEY_STORAGE_KEY, key);
			else localStorage.removeItem(API_KEY_STORAGE_KEY);
		}
		set({
			apiKey: key,
			hasApiKey: key.length > 0,
			maskedApiKey: key.length < 8 ? '****' : '****' + key.slice(-4)
		});
	},

	addMessage: (role, content) => {
		const msg: ChatMessage = {
			id: `msg_${crypto.randomUUID().slice(0, 8)}`, role, content, timestamp: Date.now()
		};
		set((s) => ({ messages: [...s.messages, msg], error: null }));
		return msg;
	},

	updateLastAssistantMessage: (content) => {
		set((s) => {
			const msgs = [...s.messages];
			const last = msgs[msgs.length - 1];
			if (last?.role === 'assistant') msgs[msgs.length - 1] = { ...last, content };
			return { messages: msgs };
		});
	},

	appendToLastAssistantMessage: (delta) => {
		set((s) => {
			const msgs = [...s.messages];
			const last = msgs[msgs.length - 1];
			if (last?.role === 'assistant') msgs[msgs.length - 1] = { ...last, content: last.content + delta };
			return { messages: msgs };
		});
	},

	addToolCallToLastMessage: (toolCall) => {
		set((s) => {
			const msgs = [...s.messages];
			const last = msgs[msgs.length - 1];
			if (last?.role === 'assistant') {
				msgs[msgs.length - 1] = { ...last, toolCalls: [...(last.toolCalls ?? []), toolCall] };
			}
			return { messages: msgs };
		});
	},

	updateToolCallStatus: (toolCallId, status, result) => {
		set((s) => {
			const msgs = [...s.messages];
			const last = msgs[msgs.length - 1];
			if (last?.role === 'assistant' && last.toolCalls) {
				msgs[msgs.length - 1] = {
					...last,
					toolCalls: last.toolCalls.map((tc) =>
						tc.id === toolCallId ? { ...tc, status, result: result ?? tc.result } : tc
					)
				};
			}
			return { messages: msgs };
		});
	},

	setStreaming: (streaming) => set({ isStreaming: streaming }),
	setError: (err) => set({ error: err, isStreaming: false }),
	clearMessages: () => set({ messages: [], error: null, isStreaming: false })
}));
