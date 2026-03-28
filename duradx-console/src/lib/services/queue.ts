/**
 * DuraDX Console - Queue Service
 *
 * API calls for queue management
 */

import { api } from '$api/client';
import type { QueueMetadata, WorkflowResponse } from '$api/types';
import { toQueue, toQueues, filterUserQueues, sortQueues, type Queue } from '$types/queue';

/**
 * Fetch all registered queues with live workflow counts
 */
export async function listQueues(): Promise<Queue[]> {
	const [metadata, workflows] = await Promise.all([
		api.get<QueueMetadata[]>('/duradx-workflow-queues-metadata'),
		api.post<WorkflowResponse[]>('/workflows', {
			limit: 500,
			sort_desc: true,
			load_input: false,
			load_output: false
		}).catch(() => [] as WorkflowResponse[])
	]);

	const queues = toQueues(metadata);

	// Enrich with live counts from recent workflows
	for (const q of queues) {
		const queueWorkflows = workflows.filter((w) => w.queue_name === q.name);
		q.pendingCount = queueWorkflows.filter(
			(w) => w.status === 'PENDING' || w.status === 'ENQUEUED'
		).length;
		q.runningCount = queueWorkflows.filter((w) => w.status === 'RUNNING').length;
	}

	return sortQueues(queues);
}

/**
 * Fetch user-visible queues (excludes internal queues)
 */
export async function listUserQueues(): Promise<Queue[]> {
	const queues = await listQueues();
	return filterUserQueues(queues);
}

/**
 * Get a specific queue by name
 */
export async function getQueue(name: string): Promise<Queue | null> {
	const queues = await listQueues();
	return queues.find((q) => q.name === name) ?? null;
}

/**
 * Get queue count
 */
export async function getQueueCount(): Promise<number> {
	const queues = await listUserQueues();
	return queues.length;
}

// Export service object for convenience
export const queueService = {
	list: listQueues,
	listUser: listUserQueues,
	get: getQueue,
	getCount: getQueueCount
};

export default queueService;