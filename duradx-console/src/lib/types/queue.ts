/**
 * DuraDX Console Domain Types - Queue
 *
 * Transformed types for UI consumption
 */

import type { QueueMetadata } from '$api/types';

// Queue domain type for UI
export interface Queue {
	name: string;
	workerConcurrency: number;
	globalConcurrency: number | null;
	priorityEnabled: boolean;
	isInternal: boolean;
	rateLimit: number | null;
	rateLimitPeriodMs: number | null;
	pendingCount: number;
	runningCount: number;
}

// Internal queue name constant
export const INTERNAL_QUEUE_NAME = '_duradx_internal';

// Transform API response to domain type
export function toQueue(response: QueueMetadata): Queue {
	return {
		name: response.name,
		workerConcurrency: response.worker_concurrency,
		globalConcurrency: response.global_concurrency,
		priorityEnabled: response.priority_enabled,
		isInternal: response.name === INTERNAL_QUEUE_NAME,
		rateLimit: null,
		rateLimitPeriodMs: null,
		pendingCount: 0,
		runningCount: 0
	};
}

// Transform array of API responses
export function toQueues(responses: QueueMetadata[]): Queue[] {
	return responses.map(toQueue);
}

// Filter out internal queues
export function filterUserQueues(queues: Queue[]): Queue[] {
	return queues.filter((q) => !q.isInternal);
}

// Sort queues by name (internal queues last)
export function sortQueues(queues: Queue[]): Queue[] {
	return [...queues].sort((a, b) => {
		if (a.isInternal && !b.isInternal) return 1;
		if (!a.isInternal && b.isInternal) return -1;
		return a.name.localeCompare(b.name);
	});
}