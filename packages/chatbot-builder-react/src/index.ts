/**
 * @duradx/chatbot-builder-react — Public API
 */

// Types
export type {
	ChatNodeType, ChatNodeConfig, ChatNode, ChatEdge, ChatEdgeType,
	ChatBuilderState, ChatFlowMeta, ChatbotFlow,
	SendMessageConfig, SendImageConfig, SendCarouselConfig, CarouselCard,
	AskQuestionConfig, AskButtonsConfig, ButtonChoice, AskQuickReplyConfig,
	IntentMatchConfig, IntentRoute, ConditionConfig, SetVariableConfig,
	AIReplyConfig, ApiCallConfig, HandoffConfig, EndChatConfig,
	GoToFlowConfig, DelayConfig, ValidationIssue, HistoryEntry, PreviewMessage
} from './types';

export { createDefaultFlowMeta, createDefaultState } from './types';
export { NODE_REGISTRY, NODE_CATEGORIES, getNodesByCategory } from './constants';

// Stores
export { useChatBuilderStore } from './store/builder-store';
export { useHistoryStore } from './store/history-store';
export { useValidationStore } from './store/validation-store';
export { useChatStore } from './store/chat-store';

// Serialization
export { serialize, serializeToJson } from './serialization/serializer';
export { deserialize, deserializeFromJson } from './serialization/deserializer';

// Validation
export { validateFlow } from './validation/rules';

// AI
export type { ChatMessage, ToolCallInfo, StreamEvent, AgentConfig, AgentContext } from './ai/types';
export { runAgent, buildAgentContext } from './ai/agent';

// Components
export { default as BuilderCanvas } from './canvas/BuilderCanvas';
export { default as BuilderToolbar } from './toolbar/BuilderToolbar';
export { default as NodePalette } from './panels/NodePalette';
export { default as PropertyPanel } from './panels/PropertyPanel';
export { default as FlowMetaPanel } from './panels/FlowMetaPanel';
export { default as ChatPreview } from './panels/ChatPreview';
