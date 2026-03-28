/**
 * Builder AI Chatbot — Type Definitions
 */

// ─── Chat Messages ───────────────────────────────────────

export interface ChatMessage {
	id: string;
	role: 'user' | 'assistant';
	content: string;
	toolCalls?: ToolCallInfo[];
	timestamp: number;
}

export interface ToolCallInfo {
	id: string;
	name: string;
	input: Record<string, unknown>;
	result?: string;
	status: 'pending' | 'running' | 'done' | 'error';
}

// ─── Streaming Events ────────────────────────────────────

export type StreamEvent =
	| { type: 'text_delta'; text: string }
	| { type: 'tool_use_start'; toolCallId: string; toolName: string }
	| { type: 'tool_use_delta'; toolCallId: string; partialJson: string }
	| { type: 'tool_use_end'; toolCallId: string; toolInput: Record<string, unknown> }
	| { type: 'message_stop' }
	| { type: 'error'; message: string };

// ─── Agent Config ────────────────────────────────────────

export type ProviderType = 'openai' | 'anthropic';

export interface AgentConfig {
	apiKey: string;
	baseUrl: string;
	model: string;
	maxTokens: number;
	provider: ProviderType;
}

export const DEFAULT_AGENT_CONFIG: Omit<AgentConfig, 'apiKey'> = {
	baseUrl: 'https://api.openai.com/v1',
	model: 'gpt-4o',
	maxTokens: 4096,
	provider: 'openai'
};

export const DEFAULT_API_KEY = '';

// ─── Agent Context ───────────────────────────────────────

export interface AgentContext {
	workflowJson: string;
	validationIssues: string[];
	nodeCount: number;
	edgeCount: number;
}

// ─── OpenAI-Compatible API Types ─────────────────────────

export interface OAIMessage {
	role: 'system' | 'user' | 'assistant' | 'tool';
	content: string | null;
	tool_calls?: OAIToolCall[];
	tool_call_id?: string;
}

export interface OAIToolCall {
	id: string;
	type: 'function';
	function: {
		name: string;
		arguments: string;
	};
}

export interface OAITool {
	type: 'function';
	function: {
		name: string;
		description: string;
		parameters: Record<string, unknown>;
		strict?: boolean;
	};
}

// ─── Anthropic API Types (kept for compatibility) ────────

export interface AnthropicMessage {
	role: 'user' | 'assistant';
	content: string | AnthropicContentBlock[];
}

export type AnthropicContentBlock =
	| { type: 'text'; text: string }
	| { type: 'tool_use'; id: string; name: string; input: Record<string, unknown> }
	| { type: 'tool_result'; tool_use_id: string; content: string };

export interface AnthropicTool {
	name: string;
	description: string;
	input_schema: Record<string, unknown>;
}

// ─── Tool Execution ──────────────────────────────────────

export interface ToolResult {
	success: boolean;
	message: string;
	data?: Record<string, unknown>;
}
