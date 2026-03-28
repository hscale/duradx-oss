/**
 * @duradx/workflow-builder-react — Public API
 *
 * Self-contained React workflow builder with zero DuraDX imports.
 * Powered by React Flow + Zustand.
 */

// Types
export type {
	NodeType, NodeConfig, BuiltinNodeType, BuilderNode, BuilderEdge, BuilderState, BuilderMode,
	WorkflowDefinition, WorkflowStep, WorkflowMeta, RetryPolicy,
	ValidationIssue, ValidationSeverity, HistoryEntry, EdgeType,
	ActivityConfig, HttpCallConfig, ConditionConfig, ParallelConfig, LoopConfig,
	WaitConfig, SignalConfig, TimerConfig, ChildWorkflowConfig, CompensationConfig,
	TransformConfig, ValidateConfig, NotifyConfig, ConditionalNext,
	// Deprecated aliases
	StepType, StepConfig, BuiltinStepType
} from './types';

export {
	createDefaultBuilderState, createDefaultWorkflowMeta, createDefaultRetryPolicy
} from './types';

// Constants
export { NODE_TYPE_REGISTRY, NODE_CATEGORIES, getNodeTypesByCategory, registerNodeTypes, registerNodeCategories } from './constants';
// Deprecated aliases
export { STEP_TYPE_REGISTRY, STEP_CATEGORIES, getStepTypesByCategory, registerStepTypes, registerCategories } from './constants';
export type { NodeTypeInfo, NodeCategory, StepTypeInfo, StepCategory } from './constants';

// Stores (Zustand)
export { useBuilderStore } from './store/builder-store';
export { useHistoryStore } from './store/history-store';
export { useValidationStore } from './store/validation-store';
export { useChatStore } from './store/chat-store';

// Serialization
export { serialize, serializeToJson } from './serialization/serializer';
export { deserialize, deserializeFromJson } from './serialization/deserializer';

// Validation
export { validateWorkflow } from './validation/rules';

// AI
export type { ChatMessage, ToolCallInfo, StreamEvent, AgentConfig, AgentContext } from './ai/types';
export { runAgent, buildAgentContext } from './ai/agent';
export { getToolDefinitions, executeTool } from './ai/tools';

// Components
export { default as BuilderCanvas } from './canvas/BuilderCanvas';
export { default as BuilderToolbar } from './toolbar/BuilderToolbar';
export { default as NodePalette } from './panels/NodePalette';
export { default as PropertyPanel, registerEditors } from './panels/PropertyPanel';
export { default as WorkflowMetaPanel } from './panels/WorkflowMetaPanel';
export { default as AIChatPanel } from './panels/AIChatPanel';
