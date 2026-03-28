/**
 * Workflow Builder — Public API
 *
 * Self-contained builder module with zero DuraDX imports.
 * Uses $holocene design system components.
 */

// Types
export type {
	StepType,
	StepConfig,
	BuilderNode,
	BuilderEdge,
	BuilderState,
	BuilderMode,
	WorkflowDefinition,
	WorkflowStep,
	WorkflowMeta,
	RetryPolicy,
	ValidationIssue,
	ValidationSeverity,
	HistoryEntry,
	EdgeType,
	ActivityConfig,
	HttpCallConfig,
	ConditionConfig,
	ParallelConfig,
	LoopConfig,
	WaitConfig,
	SignalConfig,
	TimerConfig,
	ChildWorkflowConfig,
	CompensationConfig,
	TransformConfig,
	ValidateConfig,
	NotifyConfig,
	ConditionalNext
} from './types';

// Default factories
export {
	createDefaultBuilderState,
	createDefaultWorkflowMeta,
	createDefaultRetryPolicy
} from './types';

// Constants
export { STEP_TYPE_REGISTRY, STEP_CATEGORIES, getStepTypesByCategory } from './constants';

// Stores
export { builderStore } from './store/builder-store.svelte';
export { historyStore } from './store/history-store.svelte';
export { validationStore } from './store/validation-store.svelte';

// Serialization
export { serialize, serializeToJson } from './serialization/serializer';
export { deserialize, deserializeFromJson } from './serialization/deserializer';

// Validation
export { validateWorkflow } from './validation/rules';

// AI Chatbot
export type { ChatMessage, ToolCallInfo, StreamEvent, AgentConfig, AgentContext } from './ai/types';
export { chatStore } from './store/chat-store.svelte';
export { runAgent } from './ai/agent';
export { getToolDefinitions, executeTool } from './ai/tools';
