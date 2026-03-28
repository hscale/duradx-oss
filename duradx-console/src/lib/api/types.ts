/**
 * DuraDX Console API Types
 *
 * Type definitions matching DuraDX admin server endpoints
 */

// Workflow status enum matching DuraDX backend
export type WorkflowStatus =
	| 'PENDING'
	| 'ENQUEUED'
	| 'RUNNING'
	| 'SUCCESS'
	| 'ERROR'
	| 'CANCELLED'
	| 'RETRYING';

// Workflow response from /workflows endpoint
export interface WorkflowResponse {
	WorkflowUUID: string;
	Status: WorkflowStatus;
	WorkflowName: string;
	AuthenticatedUser: string | null;
	AssumedRole: string | null;
	AuthenticatedRoles: string | null;
	Input: string | null;
	Output: string | null;
	Error: string | null;
	ExecutorID: string | null;
	ApplicationVersion: string | null;
	ApplicationID: string | null;
	Attempts: number;
	QueueName: string | null;
	DeduplicationID: string | null;
	Priority: number;
	QueuePartitionKey: string | null;
	CreatedAt: number;
	UpdatedAt: number;
	StartedAt: number | null;
	WorkflowDeadlineEpochMS: number | null;
}

// Step response from /workflows/:id/steps endpoint
export interface StepResponse {
	function_id: number;
	function_name: string;
	child_workflow_id: string | null;
	output: string;
	error: string | null;
	started_at_epoch_ms: number | null;
	completed_at_epoch_ms: number | null;
	step_id_text?: string | null;
}

// List workflows request body for POST /workflows
export interface ListWorkflowsRequest {
	workflow_uuids?: string[];
	authenticated_user?: string;
	start_time?: number;
	end_time?: number;
	status?: string;
	application_version?: string;
	workflow_name?: string;
	limit?: number;
	offset?: number;
	sort_desc?: boolean;
	workflow_id_prefix?: string;
	load_input?: boolean;
	load_output?: boolean;
	queue_name?: string;
	exclude_queue_names?: string[];
}

// Queue metadata from /duradx-workflow-queues-metadata
export interface QueueMetadata {
	name: string;
	worker_concurrency: number;
	global_concurrency: number | null;
	priority_enabled: boolean;
}

// Health response from /duradx-healthz
export interface HealthResponse {
	status: 'healthy' | 'unhealthy';
}

// Fork request for POST /workflows/:id/fork
export interface ForkRequest {
	start_step?: number;
	new_workflow_id?: string;
	application_version?: string;
}

// Fork response
export interface ForkResponse {
	workflow_id: string;
}

// Global timeout request for POST /duradx-global-timeout
export interface GlobalTimeoutRequest {
	cutoff_epoch_timestamp_ms: number;
}

// Garbage collect request for POST /duradx-garbage-collect
export interface GarbageCollectRequest {
	cutoff_epoch_timestamp_ms?: number;
	rows_threshold?: number;
}

// Workflow counts by status
export type WorkflowCounts = Record<WorkflowStatus, number>;

// All possible workflow statuses
export const WORKFLOW_STATUSES: WorkflowStatus[] = [
	'PENDING',
	'ENQUEUED',
	'RUNNING',
	'SUCCESS',
	'ERROR',
	'CANCELLED',
	'RETRYING'
];

// Check if a workflow status indicates the workflow is active
export function isActiveStatus(status: WorkflowStatus): boolean {
	return status === 'PENDING' || status === 'ENQUEUED' || status === 'RUNNING' || status === 'RETRYING';
}

// Check if a workflow can be cancelled
export function canCancel(status: WorkflowStatus): boolean {
	return status === 'PENDING' || status === 'ENQUEUED' || status === 'RUNNING';
}

// Check if a workflow can be resumed
export function canResume(status: WorkflowStatus): boolean {
	return status === 'PENDING' || status === 'CANCELLED';
}

// DAG node dependency info from /workflows/:id/state endpoint
export interface DagNodeInfo {
	id: string;
	depends_on: string[];
}

// Workflow state response from /workflows/:id/state endpoint (v2)
export interface WorkflowStateResponse {
	workflow_id: string;
	name: string;
	workflow_type: string;
	status: string;
	progress: ProgressInfo;
	started_at: number | null;
	elapsed_ms: number | null;
	dag_nodes: DagNodeInfo[] | null;
}

// Progress info within workflow state
export interface ProgressInfo {
	total_steps: number;
	completed: number;
	running: number;
	pending: number;
	failed: number;
	percentage: number;
}

// Worker info from /workers endpoint (v2)
export interface WorkerInfo {
	worker_id: string;
	worker_type: string;
	capabilities: string;
	last_heartbeat: number;
	status: string;
	current_load: number;
	max_concurrency: number;
}

// Workflow event from /workflows/:id/events endpoint (v2)
export interface WorkflowEvent {
	id: number;
	workflow_uuid: string;
	event_type: string;
	node_id: string | null;
	payload: string | null;
	created_at: number;
}

// Status display configuration
export interface StatusConfig {
	label: string;
	color: string;
	bgColor: string;
}

export const STATUS_CONFIG: Record<WorkflowStatus, StatusConfig> = {
	PENDING: {
		label: 'Pending',
		color: 'text-gray-700 dark:text-gray-300',
		bgColor: 'bg-gray-100 dark:bg-gray-800'
	},
	ENQUEUED: {
		label: 'Enqueued',
		color: 'text-violet-700 dark:text-violet-300',
		bgColor: 'bg-violet-100 dark:bg-violet-900'
	},
	RUNNING: {
		label: 'Running',
		color: 'text-cyan-700 dark:text-cyan-300',
		bgColor: 'bg-cyan-100 dark:bg-cyan-900'
	},
	SUCCESS: {
		label: 'Success',
		color: 'text-green-700 dark:text-green-300',
		bgColor: 'bg-green-100 dark:bg-green-900'
	},
	ERROR: {
		label: 'Error',
		color: 'text-red-700 dark:text-red-300',
		bgColor: 'bg-red-100 dark:bg-red-900'
	},
	CANCELLED: {
		label: 'Cancelled',
		color: 'text-orange-700 dark:text-orange-300',
		bgColor: 'bg-orange-100 dark:bg-orange-900'
	},
	RETRYING: {
		label: 'Retrying',
		color: 'text-yellow-700 dark:text-yellow-300',
		bgColor: 'bg-yellow-100 dark:bg-yellow-900'
	}
};