/**
 * Workflow Builder — Core Types
 *
 * Self-contained type system for the visual workflow builder.
 * Zero imports from $api, $services, $stores.
 */

// ─── Node Types ───────────────────────────────────────────

/** Built-in DuraDX node types. Consumers can register additional types via registerNodeTypes(). */
export type BuiltinNodeType =
	| 'activity'
	| 'httpCall'
	| 'condition'
	| 'parallel'
	| 'loop'
	| 'wait'
	| 'signal'
	| 'timer'
	| 'childWorkflow'
	| 'compensation'
	| 'transform'
	| 'validate'
	| 'notify';

/** Node type — extensible string. Built-in types + any custom types registered by the consumer. */
export type NodeType = BuiltinNodeType | (string & {});

// ─── Node Configuration (per type) ───────────────────────

export interface ActivityConfig {
	functionName: string;
	taskQueue: string;
	retryPolicy?: RetryPolicy;
	timeout?: number;
}

export interface HttpCallConfig {
	method: 'GET' | 'POST' | 'PUT' | 'PATCH' | 'DELETE';
	url: string;
	headers?: Record<string, string>;
	body?: string;
	timeout?: number;
	retryPolicy?: RetryPolicy;
}

export interface ConditionConfig {
	expression: string;
	trueBranch: string; // node id
	falseBranch: string; // node id
}

export interface ParallelConfig {
	branches: string[][]; // arrays of node ids per branch
	waitAll: boolean;
}

export interface LoopConfig {
	condition: string;
	maxIterations: number;
	body: string[]; // node ids
}

export interface WaitConfig {
	duration: string; // ISO 8601 duration or expression
}

export interface SignalConfig {
	signalName: string;
	direction: 'send' | 'receive';
	payload?: string;
}

export interface TimerConfig {
	cronExpression?: string;
	delay?: string;
}

export interface ChildWorkflowConfig {
	workflowName: string;
	input?: string;
	taskQueue?: string;
}

export interface CompensationConfig {
	compensateFor: string; // node id
	functionName: string;
}

export interface TransformConfig {
	expression: string;
	outputVariable?: string;
}

export interface ValidateConfig {
	schema: string; // JSON Schema
	input: string;
}

export interface NotifyConfig {
	channel: 'email' | 'slack' | 'webhook';
	target: string;
	message: string;
}

export interface RetryPolicy {
	maxAttempts: number;
	initialInterval: string;
	backoffCoefficient: number;
	maxInterval?: string;
}

export type NodeConfig =
	| ActivityConfig
	| HttpCallConfig
	| ConditionConfig
	| ParallelConfig
	| LoopConfig
	| WaitConfig
	| SignalConfig
	| TimerConfig
	| ChildWorkflowConfig
	| CompensationConfig
	| TransformConfig
	| ValidateConfig
	| NotifyConfig;

// ─── Builder Node ────────────────────────────────────────

export interface BuilderNode {
	id: string;
	type: NodeType;
	label: string;
	description?: string;
	config: NodeConfig;
	position: { x: number; y: number };
	metadata?: Record<string, unknown>;
}

// ─── Builder Edge ────────────────────────────────────────

export type EdgeType = 'default' | 'conditional' | 'error';

export interface BuilderEdge {
	id: string;
	source: string;
	target: string;
	sourceHandle?: string; // e.g. 'true', 'false', 'body', 'exit', 'branch-0'
	targetHandle?: string; // e.g. 'loop-back'
	type: EdgeType;
	label?: string;
	condition?: string; // for conditional edges
}

// ─── Workflow Definition (serialized format) ─────────────

export interface WorkflowDefinition {
	id: string;
	name: string;
	description?: string;
	version: number;
	queueName?: string;
	priority?: number;
	timeout?: number;
	retryPolicy?: RetryPolicy;
	steps: WorkflowStep[];
	metadata?: Record<string, unknown>;
	createdAt?: string;
	updatedAt?: string;
}

export interface WorkflowStep {
	id: string;
	type: NodeType;
	label: string;
	description?: string;
	config: NodeConfig;
	next?: string | ConditionalNext[];
	metadata?: Record<string, unknown>;
}

export interface ConditionalNext {
	condition: string;
	target: string;
	label?: string;
}

// ─── Builder State (internal runtime) ────────────────────

export interface BuilderState {
	workflow: WorkflowMeta;
	nodes: BuilderNode[];
	edges: BuilderEdge[];
	selectedNodeId: string | null;
	selectedEdgeId: string | null;
	isDirty: boolean;
	mode: BuilderMode;
	zoom: number;
	pan: { x: number; y: number };
}

export interface WorkflowMeta {
	id: string;
	name: string;
	description: string;
	version: number;
	queueName: string;
	priority: number;
	timeout: number;
	retryPolicy: RetryPolicy;
}

export type BuilderMode = 'select' | 'connect' | 'pan';

// ─── Validation ──────────────────────────────────────────

export type ValidationSeverity = 'error' | 'warning' | 'info';

export interface ValidationIssue {
	id: string;
	nodeId?: string;
	edgeId?: string;
	severity: ValidationSeverity;
	message: string;
	field?: string;
}

// ─── History ─────────────────────────────────────────────

export interface HistoryEntry {
	timestamp: number;
	label: string;
	nodes: BuilderNode[];
	edges: BuilderEdge[];
}

// ─── Default factories ───────────────────────────────────

export function createDefaultRetryPolicy(): RetryPolicy {
	return {
		maxAttempts: 3,
		initialInterval: '1s',
		backoffCoefficient: 2,
		maxInterval: '30s'
	};
}

export function createDefaultWorkflowMeta(): WorkflowMeta {
	return {
		id: crypto.randomUUID(),
		name: 'Untitled Workflow',
		description: '',
		version: 1,
		queueName: 'default',
		priority: 0,
		timeout: 3600,
		retryPolicy: createDefaultRetryPolicy()
	};
}

export function createDefaultBuilderState(): BuilderState {
	return {
		workflow: createDefaultWorkflowMeta(),
		nodes: [],
		edges: [],
		selectedNodeId: null,
		selectedEdgeId: null,
		isDirty: false,
		mode: 'select',
		zoom: 1,
		pan: { x: 0, y: 0 }
	};
}

// ─── Deprecated Aliases (backward compat) ────────────────

/** @deprecated Use NodeType */
export type StepType = NodeType;
/** @deprecated Use BuiltinNodeType */
export type BuiltinStepType = BuiltinNodeType;
/** @deprecated Use NodeConfig */
export type StepConfig = NodeConfig;
