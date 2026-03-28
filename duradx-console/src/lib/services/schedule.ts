/**
 * DuraDX Console - Schedule Service
 */

import { api } from '$api/client';

export interface ScheduleInfo {
	name: string;
	workflow_name: string;
	cron_expression: string;
	paused: boolean;
	last_run_at: number | null;
	next_run_at: string | null;
}

export interface TriggerResult {
	workflow_id: string;
	name: string;
	triggered_at: string;
}

export async function listSchedules(): Promise<ScheduleInfo[]> {
	return api.get<ScheduleInfo[]>('/schedules');
}

export async function pauseSchedule(name: string): Promise<void> {
	await api.post(`/schedules/${encodeURIComponent(name)}/pause`);
}

export async function resumeSchedule(name: string): Promise<void> {
	await api.post(`/schedules/${encodeURIComponent(name)}/resume`);
}

export async function triggerSchedule(name: string): Promise<TriggerResult> {
	return api.post<TriggerResult>(`/schedules/${encodeURIComponent(name)}/trigger`);
}

export async function updateCron(name: string, cronExpression: string): Promise<void> {
	await api.post(`/schedules/${encodeURIComponent(name)}/cron`, { cron_expression: cronExpression });
}

export const scheduleService = {
	list: listSchedules,
	pause: pauseSchedule,
	resume: resumeSchedule,
	trigger: triggerSchedule,
	updateCron
};
