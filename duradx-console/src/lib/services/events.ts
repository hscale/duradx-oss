import { api } from '$api/client';
import type { WorkflowEvent } from '$api/types';

export const eventService = {
	async list(
		workflowId: string,
		limit = 100,
		offset = 0
	): Promise<WorkflowEvent[]> {
		return api.get<WorkflowEvent[]>(
			`/workflows/${encodeURIComponent(workflowId)}/events?limit=${limit}&offset=${offset}`
		);
	}
};
