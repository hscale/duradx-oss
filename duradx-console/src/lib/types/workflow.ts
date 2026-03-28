/**
 * DuraDX Console Domain Types - Workflow
 *
 * Transformed types for UI consumption
 */

import type { WorkflowResponse, StepResponse, WorkflowStatus } from '$api/types';

// Workflow domain type for UI
export interface Workflow {
	workflowId: string;
	workflowName: string;
	status: WorkflowStatus;
	input: unknown | null;
	output: unknown | null;
	error: string | null;
	executorId: string | null;
	applicationVersion: string | null;
	applicationId: string | null;
	queueName: string | null;
	priority: number;
	attempts: number;
	authenticatedUser: string | null;
	deduplicationId: string | null;
	createdAt: Date;
	updatedAt: Date;
	startedAt: Date | null;
	deadline: Date | null;
	isRunning: boolean;
	canCancel: boolean;
	canResume: boolean;
}

// Step domain type for UI
export interface Step {
	id: number;
	name: string;
	childWorkflowId: string | null;
	output: unknown | null;
	error: string | null;
	startedAt: Date | null;
	completedAt: Date | null;
	duration: number | null;
	isSuccess: boolean;
	isFailed: boolean;
	isPending: boolean;
	isRetrying: boolean;
	stepIdText: string | null;
}

// Parse JSON safely, return null on failure
function parseJson(value: string | null): unknown | null {
	if (!value) return null;
	try {
		return JSON.parse(value);
	} catch {
		return value;
	}
}

// Decode base64-encoded step output then JSON parse
function decodeStepOutput(value: string | null): unknown | null {
	if (!value || value === 'null') return null;
	try {
		const decoded = atob(value);
		return parseJson(decoded);
	} catch {
		// not base64 — try raw JSON parse
		return parseJson(value);
	}
}

// Transform API response to domain type
export function toWorkflow(response: WorkflowResponse): Workflow {
	const status = response.Status;
	const isRunning = status === 'RUNNING';
	const canCancel = status === 'PENDING' || status === 'ENQUEUED' || status === 'RUNNING';
	const canResume = status === 'PENDING' || status === 'CANCELLED';

	return {
		workflowId: response.WorkflowUUID,
		workflowName: response.WorkflowName,
		status,
		input: parseJson(response.Input),
		output: parseJson(response.Output),
		error: response.Error,
		executorId: response.ExecutorID,
		applicationVersion: response.ApplicationVersion,
		applicationId: response.ApplicationID,
		queueName: response.QueueName,
		priority: response.Priority,
		attempts: response.Attempts,
		authenticatedUser: response.AuthenticatedUser,
		deduplicationId: response.DeduplicationID,
		createdAt: new Date(response.CreatedAt),
		updatedAt: new Date(response.UpdatedAt),
		startedAt: response.StartedAt ? new Date(response.StartedAt) : null,
		deadline: response.WorkflowDeadlineEpochMS ? new Date(response.WorkflowDeadlineEpochMS) : null,
		isRunning,
		canCancel,
		canResume
	};
}

// Transform API step response to domain type
export function toStep(response: StepResponse): Step {
	const hasOutput = response.output && response.output !== 'null';
	const hasError = !!response.error;
	const isCompleted = response.completed_at_epoch_ms !== null;

	const startedAt = response.started_at_epoch_ms ? new Date(response.started_at_epoch_ms) : null;
	const completedAt = response.completed_at_epoch_ms
		? new Date(response.completed_at_epoch_ms)
		: null;

	let duration: number | null = null;
	if (startedAt && completedAt) {
		duration = completedAt.getTime() - startedAt.getTime();
	}

	// A step is retrying when it has an error but is not yet completed
	// (error present but completed_at is null means still in retry backoff)
	const isRetrying = hasError && !isCompleted;

	return {
		id: response.function_id,
		name: response.function_name,
		childWorkflowId: response.child_workflow_id,
		output: decodeStepOutput(response.output),
		error: response.error,
		startedAt,
		completedAt,
		duration,
		isSuccess: isCompleted && !hasError && !!hasOutput,
		isFailed: hasError && isCompleted,
		isPending: !isCompleted && !hasError,
		isRetrying,
		stepIdText: response.step_id_text ?? null
	};
}

// Transform array of API responses
export function toWorkflows(responses: WorkflowResponse[]): Workflow[] {
	return responses.map(toWorkflow);
}

// Transform array of step responses
export function toSteps(responses: StepResponse[]): Step[] {
	return responses.map(toStep);
}