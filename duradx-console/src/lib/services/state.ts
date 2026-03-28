import { api } from '$api/client';
import type { WorkflowStateResponse } from '$api/types';

export const stateService = {
	async get(workflowId: string): Promise<WorkflowStateResponse> {
		return api.get<WorkflowStateResponse>(`/workflows/${encodeURIComponent(workflowId)}/state`);
	}
};
