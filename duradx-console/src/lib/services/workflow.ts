/**
 * DuraDX Console - Workflow Service
 *
 * API calls for workflow management
 */

import { api } from '$api/client';
import type {
	WorkflowResponse,
	StepResponse,
	ListWorkflowsRequest,
	ForkRequest,
	ForkResponse,
	WorkflowCounts,
	WorkflowStatus,
	WORKFLOW_STATUSES
} from '$api/types';
import { toWorkflow, toWorkflows, toStep, toSteps, type Workflow, type Step } from '$types/workflow';

/**
 * Fetch a list of workflows with optional filters
 */
export async function listWorkflows(params: ListWorkflowsRequest = {}): Promise<Workflow[]> {
	const response = await api.post<WorkflowResponse[]>('/workflows', params);
	return toWorkflows(response);
}

/**
 * Fetch a single workflow by ID
 */
export async function getWorkflow(id: string): Promise<Workflow> {
	const response = await api.get<WorkflowResponse>(`/workflows/${encodeURIComponent(id)}`);
	return toWorkflow(response);
}

/**
 * Fetch steps for a workflow
 */
export async function getWorkflowSteps(id: string): Promise<Step[]> {
	const response = await api.get<StepResponse[]>(`/workflows/${encodeURIComponent(id)}/steps`);
	return toSteps(response);
}

/**
 * Cancel a running workflow
 */
export async function cancelWorkflow(id: string): Promise<void> {
	await api.post<void>(`/workflows/${encodeURIComponent(id)}/cancel`);
}

/**
 * Resume a paused/cancelled workflow
 */
export async function resumeWorkflow(id: string): Promise<void> {
	await api.post<void>(`/workflows/${encodeURIComponent(id)}/resume`);
}

/**
 * Fork a workflow, optionally from a specific step
 */
export async function forkWorkflow(id: string, params?: ForkRequest): Promise<string> {
	const response = await api.post<ForkResponse>(
		`/workflows/${encodeURIComponent(id)}/fork`,
		params
	);
	return response.workflow_id;
}

/**
 * Get workflow counts by status.
 * Fetches all workflows in one request and counts client-side.
 * limit:0 returns 0 rows — never use it for counting.
 */
export async function getWorkflowCounts(): Promise<WorkflowCounts> {
	const counts: WorkflowCounts = {
		PENDING: 0,
		ENQUEUED: 0,
		RUNNING: 0,
		SUCCESS: 0,
		ERROR: 0,
		CANCELLED: 0,
		RETRYING: 0
	};

	const workflows = await api.post<WorkflowResponse[]>('/workflows', {
		limit: 5000,
		load_input: false,
		load_output: false,
		sort_desc: false,
		exclude_queue_names: ['_duradx_internal']
	});

	for (const w of workflows) {
		const s = w.Status as WorkflowStatus;
		if (s in counts) counts[s]++;
	}

	return counts;
}

/**
 * Get recent workflows (last N)
 */
export async function getRecentWorkflows(limit: number = 10): Promise<Workflow[]> {
	return listWorkflows({
		limit,
		sort_desc: true,
		load_input: false,
		load_output: false
	});
}

/**
 * Search workflows by ID prefix
 */
export async function searchWorkflowsById(prefix: string): Promise<Workflow[]> {
	return listWorkflows({
		workflow_id_prefix: prefix,
		limit: 50,
		sort_desc: true
	});
}

/**
 * Get workflows by queue name
 */
export async function getWorkflowsByQueue(queueName: string): Promise<Workflow[]> {
	return listWorkflows({
		queue_name: queueName,
		limit: 100,
		sort_desc: true
	});
}

/**
 * Get active workflows (pending, enqueued, running, retrying)
 */
export async function getActiveWorkflows(): Promise<Workflow[]> {
	const activeStatuses: WorkflowStatus[] = ['PENDING', 'ENQUEUED', 'RUNNING', 'RETRYING'];

	const promises = activeStatuses.map((status) =>
		listWorkflows({
			status,
			limit: 100,
			sort_desc: true
		})
	);

	const results = await Promise.all(promises);
	const all = results.flat();

	// Sort by created date descending
	return all.sort((a, b) => b.createdAt.getTime() - a.createdAt.getTime());
}

/**
 * Get failed workflows
 */
export async function getFailedWorkflows(limit: number = 50): Promise<Workflow[]> {
	return listWorkflows({
		status: 'ERROR',
		limit,
		sort_desc: true
	});
}

/**
 * Run an inline workflow definition
 */
export async function runInline(
	definition: unknown,
	input?: unknown,
	queueName?: string
): Promise<{ workflow_id: string; status: string; queue_name: string }> {
	return api.post('/workflow/run', {
		definition,
		input: input ?? null,
		queue_name: queueName ?? 'example-agents',
	});
}

/**
 * Get the status of an inline workflow run
 */
export interface InlineRunStatus {
	workflow_id: string;
	status: string;
	output?: string | null;
	error?: string | null;
	steps?: { step_name: string; status: string; output?: string | null; error?: string | null }[];
}

export async function getInlineRunStatus(id: string): Promise<InlineRunStatus> {
	return api.get<InlineRunStatus>(`/workflow/run/${encodeURIComponent(id)}`);
}

// Export service object for convenience
export const workflowService = {
	list: listWorkflows,
	get: getWorkflow,
	getSteps: getWorkflowSteps,
	cancel: cancelWorkflow,
	resume: resumeWorkflow,
	fork: forkWorkflow,
	getCounts: getWorkflowCounts,
	getRecent: getRecentWorkflows,
	searchById: searchWorkflowsById,
	getByQueue: getWorkflowsByQueue,
	getActive: getActiveWorkflows,
	getFailed: getFailedWorkflows,
	runInline,
	getInlineRunStatus,
	async getStepStream(workflowId: string, key: string, offset = 0, limit = 100): Promise<unknown[]> {
		return api.get<unknown[]>(`/workflows/${workflowId}/streams/${encodeURIComponent(key)}?offset=${offset}&limit=${limit}`);
	}
};

export default workflowService;