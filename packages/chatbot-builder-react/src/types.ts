/**
 * Chatbot Builder — Core Types
 */

export type ChatNodeType =
	| 'sendMessage' | 'sendImage' | 'sendCarousel'
	| 'askQuestion' | 'askButtons' | 'askQuickReply'
	| 'intentMatch' | 'condition' | 'setVariable'
	| 'aiReply' | 'apiCall' | 'handoff' | 'endChat' | 'goToFlow' | 'delay';

export interface SendMessageConfig { text: string; typing?: boolean; typingDelay?: number; }
export interface SendImageConfig { url: string; caption?: string; }
export interface CarouselCard { title: string; subtitle?: string; imageUrl?: string; buttons?: ButtonChoice[]; }
export interface SendCarouselConfig { cards: CarouselCard[]; }
export interface AskQuestionConfig { prompt: string; variableName: string; validation?: string; errorMessage?: string; }
export interface ButtonChoice { id: string; label: string; value?: string; }
export interface AskButtonsConfig { prompt: string; buttons: ButtonChoice[]; }
export interface AskQuickReplyConfig { prompt: string; replies: string[]; variableName: string; }
export interface IntentRoute { intent: string; confidence?: number; }
export interface IntentMatchConfig { intents: IntentRoute[]; fallbackMessage?: string; }
export interface ConditionConfig { expression: string; }
export interface SetVariableConfig { variableName: string; value: string; }
export interface AIReplyConfig { model: string; systemPrompt: string; maxTokens?: number; temperature?: number; }
export interface ApiCallConfig { method: 'GET' | 'POST' | 'PUT' | 'DELETE'; url: string; headers?: Record<string, string>; body?: string; resultVariable?: string; }
export interface HandoffConfig { department?: string; message?: string; }
export interface EndChatConfig { message?: string; }
export interface GoToFlowConfig { flowId: string; flowName: string; }
export interface DelayConfig { duration: number; showTyping?: boolean; }

export type ChatNodeConfig =
	| SendMessageConfig | SendImageConfig | SendCarouselConfig
	| AskQuestionConfig | AskButtonsConfig | AskQuickReplyConfig
	| IntentMatchConfig | ConditionConfig | SetVariableConfig
	| AIReplyConfig | ApiCallConfig | HandoffConfig
	| EndChatConfig | GoToFlowConfig | DelayConfig;

export interface ChatNode {
	id: string;
	type: ChatNodeType;
	label: string;
	description?: string;
	config: ChatNodeConfig;
	position: { x: number; y: number };
}

export type ChatEdgeType = 'default' | 'button' | 'intent' | 'condition';

export interface ChatEdge {
	id: string;
	source: string;
	target: string;
	sourceHandle?: string;
	targetHandle?: string;
	type: ChatEdgeType;
	label?: string;
}

export interface ChatbotFlow {
	id: string;
	name: string;
	description?: string;
	version: number;
	nodes: ChatNode[];
	edges: ChatEdge[];
	variables?: Record<string, string>;
	updatedAt?: string;
}

export interface ChatBuilderState {
	flow: ChatFlowMeta;
	nodes: ChatNode[];
	edges: ChatEdge[];
	selectedNodeId: string | null;
	selectedEdgeId: string | null;
	isDirty: boolean;
	mode: 'select' | 'connect' | 'pan';
	zoom: number;
	pan: { x: number; y: number };
}

export interface ChatFlowMeta {
	id: string;
	name: string;
	description: string;
	version: number;
	variables: Record<string, string>;
}

export interface ValidationIssue {
	id: string;
	nodeId?: string;
	severity: 'error' | 'warning' | 'info';
	message: string;
	field?: string;
}

export interface HistoryEntry {
	timestamp: number;
	label: string;
	nodes: ChatNode[];
	edges: ChatEdge[];
}

export interface PreviewMessage {
	id: string;
	sender: 'bot' | 'user';
	type: 'text' | 'image' | 'buttons' | 'quickReply' | 'carousel' | 'typing' | 'system';
	content: string;
	buttons?: ButtonChoice[];
	replies?: string[];
	cards?: CarouselCard[];
	nodeId: string;
}

export function createDefaultFlowMeta(): ChatFlowMeta {
	return { id: crypto.randomUUID(), name: 'Untitled Chatbot', description: '', version: 1, variables: {} };
}

export function createDefaultState(): ChatBuilderState {
	return {
		flow: createDefaultFlowMeta(), nodes: [], edges: [],
		selectedNodeId: null, selectedEdgeId: null, isDirty: false,
		mode: 'select', zoom: 1, pan: { x: 0, y: 0 }
	};
}
