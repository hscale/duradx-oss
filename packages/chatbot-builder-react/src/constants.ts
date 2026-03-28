/**
 * Chatbot Builder — Node Type Registry
 */
import type { ChatNodeType, ChatNodeConfig } from './types';

export interface ChatNodeInfo {
	type: ChatNodeType;
	label: string;
	description: string;
	icon: string;
	category: ChatNodeCategory;
	color: string;
	colorHex: string;
	defaultConfig: () => ChatNodeConfig;
}

export type ChatNodeCategory = 'message' | 'input' | 'logic' | 'integration' | 'action';

export const NODE_CATEGORIES: Record<ChatNodeCategory, { label: string; description: string }> = {
	message: { label: 'Messages', description: 'Bot sends content to user' },
	input: { label: 'User Input', description: 'Collect input from user' },
	logic: { label: 'Logic', description: 'Routing and variables' },
	integration: { label: 'Integration', description: 'External services and AI' },
	action: { label: 'Actions', description: 'Handoff, navigation, delay' }
};

export const NODE_REGISTRY: Record<ChatNodeType, ChatNodeInfo> = {
	sendMessage: {
		type: 'sendMessage', label: 'Send Message', description: 'Bot sends a text message',
		icon: 'M8 12h.01M12 12h.01M16 12h.01M21 12c0 4.418-4.03 8-9 8a9.863 9.863 0 01-4.255-.949L3 20l1.395-3.72C3.512 15.042 3 13.574 3 12c0-4.418 4.03-8 9-8s9 3.582 9 8z',
		category: 'message', color: 'blue', colorHex: '#3b82f6',
		defaultConfig: () => ({ text: '', typing: true, typingDelay: 1000 })
	},
	sendImage: {
		type: 'sendImage', label: 'Send Image', description: 'Bot sends an image with caption',
		icon: 'M4 16l4.586-4.586a2 2 0 012.828 0L16 16m-2-2l1.586-1.586a2 2 0 012.828 0L20 14m-6-6h.01M6 20h12a2 2 0 002-2V6a2 2 0 00-2-2H6a2 2 0 00-2 2v12a2 2 0 002 2z',
		category: 'message', color: 'indigo', colorHex: '#6366f1',
		defaultConfig: () => ({ url: '', caption: '' })
	},
	sendCarousel: {
		type: 'sendCarousel', label: 'Carousel', description: 'Bot sends scrollable cards',
		icon: 'M19 11H5m14 0a2 2 0 012 2v6a2 2 0 01-2 2H5a2 2 0 01-2-2v-6a2 2 0 012-2m14 0V9a2 2 0 00-2-2M5 11V9a2 2 0 012-2m0 0V5a2 2 0 012-2h6a2 2 0 012 2v2M7 7h10',
		category: 'message', color: 'violet', colorHex: '#8b5cf6',
		defaultConfig: () => ({ cards: [{ title: 'Card 1', subtitle: '', buttons: [] }] })
	},
	askQuestion: {
		type: 'askQuestion', label: 'Ask Question', description: 'Ask user for free text input',
		icon: 'M8.228 9c.549-1.165 2.03-2 3.772-2 2.21 0 4 1.343 4 3 0 1.4-1.278 2.575-3.006 2.907-.542.104-.994.54-.994 1.093m0 3h.01M21 12a9 9 0 11-18 0 9 9 0 0118 0z',
		category: 'input', color: 'cyan', colorHex: '#06b6d4',
		defaultConfig: () => ({ prompt: '', variableName: 'user_input' })
	},
	askButtons: {
		type: 'askButtons', label: 'Button Choice', description: 'Show buttons for user to pick',
		icon: 'M4 5a1 1 0 011-1h14a1 1 0 011 1v2a1 1 0 01-1 1H5a1 1 0 01-1-1V5zM4 13a1 1 0 011-1h6a1 1 0 011 1v6a1 1 0 01-1 1H5a1 1 0 01-1-1v-6zM16 13a1 1 0 011-1h2a1 1 0 011 1v6a1 1 0 01-1 1h-2a1 1 0 01-1-1v-6z',
		category: 'input', color: 'teal', colorHex: '#14b8a6',
		defaultConfig: () => ({ prompt: '', buttons: [{ id: 'btn_1', label: 'Option 1' }, { id: 'btn_2', label: 'Option 2' }] })
	},
	askQuickReply: {
		type: 'askQuickReply', label: 'Quick Reply', description: 'Show quick reply chips',
		icon: 'M7 8h10M7 12h4m1 8l-4-4H5a2 2 0 01-2-2V6a2 2 0 012-2h14a2 2 0 012 2v8a2 2 0 01-2 2h-3l-4 4z',
		category: 'input', color: 'emerald', colorHex: '#10b981',
		defaultConfig: () => ({ prompt: '', replies: ['Yes', 'No'], variableName: 'choice' })
	},
	intentMatch: {
		type: 'intentMatch', label: 'Intent Match', description: 'Route by detected user intent',
		icon: 'M9.663 17h4.673M12 3v1m6.364 1.636l-.707.707M21 12h-1M4 12H3m3.343-5.657l-.707-.707m2.828 9.9a5 5 0 117.072 0l-.548.547A3.374 3.374 0 0014 18.469V19a2 2 0 11-4 0v-.531c0-.895-.356-1.754-.988-2.386l-.548-.547z',
		category: 'logic', color: 'amber', colorHex: '#f59e0b',
		defaultConfig: () => ({ intents: [{ intent: 'greeting' }, { intent: 'farewell' }], fallbackMessage: "I didn't understand that." })
	},
	condition: {
		type: 'condition', label: 'Condition', description: 'Branch on expression',
		icon: 'M8 9l4-4 4 4m0 6l-4 4-4-4',
		category: 'logic', color: 'orange', colorHex: '#f97316',
		defaultConfig: () => ({ expression: '' })
	},
	setVariable: {
		type: 'setVariable', label: 'Set Variable', description: 'Store a value in conversation',
		icon: 'M7 16V4m0 0L3 8m4-4l4 4m6 0v12m0 0l4-4m-4 4l-4-4',
		category: 'logic', color: 'slate', colorHex: '#64748b',
		defaultConfig: () => ({ variableName: '', value: '' })
	},
	aiReply: {
		type: 'aiReply', label: 'AI Reply', description: 'Generate response with LLM',
		icon: 'M9.813 15.904L9 18.75l-.813-2.846a4.5 4.5 0 00-3.09-3.09L2.25 12l2.846-.813a4.5 4.5 0 003.09-3.09L9 5.25l.813 2.846a4.5 4.5 0 003.09 3.09L15.75 12l-2.846.813a4.5 4.5 0 00-3.09 3.09z',
		category: 'integration', color: 'purple', colorHex: '#a855f7',
		defaultConfig: () => ({ model: 'gpt-4o', systemPrompt: 'You are a helpful assistant.', maxTokens: 500, temperature: 0.7 })
	},
	apiCall: {
		type: 'apiCall', label: 'API Call', description: 'Call an external API',
		icon: 'M21 12a9 9 0 01-9 9m9-9a9 9 0 00-9-9m9 9H3m9 9a9 9 0 01-9-9m9 9c1.657 0 3-4.03 3-9s-1.343-9-3-9m0 18c-1.657 0-3-4.03-3-9s1.343-9 3-9',
		category: 'integration', color: 'sky', colorHex: '#0ea5e9',
		defaultConfig: () => ({ method: 'GET' as const, url: '', resultVariable: 'api_result' })
	},
	handoff: {
		type: 'handoff', label: 'Handoff', description: 'Transfer to human agent',
		icon: 'M17 20h5v-2a3 3 0 00-5.356-1.857M17 20H7m10 0v-2c0-.656-.126-1.283-.356-1.857M7 20H2v-2a3 3 0 015.356-1.857M7 20v-2c0-.656.126-1.283.356-1.857m0 0a5.002 5.002 0 019.288 0M15 7a3 3 0 11-6 0 3 3 0 016 0z',
		category: 'action', color: 'rose', colorHex: '#f43f5e',
		defaultConfig: () => ({ department: '', message: 'Transferring you to a human agent...' })
	},
	endChat: {
		type: 'endChat', label: 'End Chat', description: 'End the conversation',
		icon: 'M6 18L18 6M6 6l12 12',
		category: 'action', color: 'red', colorHex: '#ef4444',
		defaultConfig: () => ({ message: 'Thanks for chatting! Goodbye.' })
	},
	goToFlow: {
		type: 'goToFlow', label: 'Go To Flow', description: 'Jump to another chatbot flow',
		icon: 'M13.828 10.172a4 4 0 00-5.656 0l-4 4a4 4 0 105.656 5.656l1.102-1.101',
		category: 'action', color: 'indigo', colorHex: '#6366f1',
		defaultConfig: () => ({ flowId: '', flowName: '' })
	},
	delay: {
		type: 'delay', label: 'Delay', description: 'Wait before next message',
		icon: 'M12 8v4l3 3m6-3a9 9 0 11-18 0 9 9 0 0118 0z',
		category: 'action', color: 'gray', colorHex: '#9ca3af',
		defaultConfig: () => ({ duration: 1000, showTyping: true })
	}
};

export const NODE_SPACING_Y = 120;

export function getNodesByCategory(): Map<ChatNodeCategory, ChatNodeInfo[]> {
	const map = new Map<ChatNodeCategory, ChatNodeInfo[]>();
	const order: ChatNodeCategory[] = ['message', 'input', 'logic', 'integration', 'action'];
	for (const cat of order) map.set(cat, []);
	for (const info of Object.values(NODE_REGISTRY)) map.get(info.category)!.push(info);
	return map;
}
