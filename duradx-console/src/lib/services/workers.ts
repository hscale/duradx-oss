/**
 * DuraDX Console - Workers Service
 *
 * API calls for worker monitoring
 */

import { api } from '$api/client';
import type { WorkerInfo } from '$api/types';

/**
 * Fetch the list of registered workers
 */
export async function listWorkers(): Promise<WorkerInfo[]> {
	return api.get<WorkerInfo[]>('/workers');
}

// Export service object for convenience
export const workerService = {
	list: listWorkers
};

export default workerService;
