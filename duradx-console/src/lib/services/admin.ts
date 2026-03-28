/**
 * DuraDX Console - Admin Service
 */

import { api } from '$api/client';

interface GarbageCollectRequest {
	cutoff_epoch_timestamp_ms?: number;
	rows_threshold?: number;
}

export async function triggerRecovery(executorIds: string[]): Promise<string[]> {
	const recovered = await api.post<string[]>('/duradx-workflow-recovery', executorIds);
	return recovered ?? [];
}

export async function globalTimeout(cutoffMs: number): Promise<void> {
	await api.post('/duradx-global-timeout', {
		cutoff_epoch_timestamp_ms: cutoffMs
	});
}

export async function garbageCollect(opts: GarbageCollectRequest): Promise<void> {
	await api.post('/duradx-garbage-collect', opts);
}

export async function deactivate(): Promise<string> {
	return api.get<string>('/deactivate');
}

export const adminService = {
	triggerRecovery,
	globalTimeout,
	garbageCollect,
	deactivate
};

export default adminService;
