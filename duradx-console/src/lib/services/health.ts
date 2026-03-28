/**
 * DuraDX Console - Health Service
 *
 * API calls for health monitoring only.
 * Admin operations (recovery, timeout, GC) live in admin.ts.
 */

import { api } from '$api/client';
import type { HealthResponse } from '$api/types';
import type { HealthStatus, SystemHealth } from '$types/common';

/**
 * Check if the DuraDX server is healthy
 */
export async function checkHealth(): Promise<boolean> {
	try {
		const response = await api.get<HealthResponse>('/duradx-healthz');
		return response.status === 'healthy';
	} catch {
		return false;
	}
}

/**
 * Get detailed health status
 */
export async function getHealthStatus(): Promise<SystemHealth> {
	try {
		const response = await api.get<HealthResponse>('/duradx-healthz');
		return {
			status: response.status as HealthStatus,
			lastChecked: new Date(),
			error: null
		};
	} catch (error) {
		return {
			status: 'unhealthy',
			lastChecked: new Date(),
			error: error instanceof Error ? error.message : 'Unknown error'
		};
	}
}

/**
 * Poll health status at regular intervals
 */
export function createHealthPoller(
	interval: number,
	onHealthChange: (health: SystemHealth) => void
): { start: () => void; stop: () => void } {
	let timerId: ReturnType<typeof setInterval> | null = null;
	let lastStatus: HealthStatus | null = null;

	const poll = async () => {
		const health = await getHealthStatus();
		if (health.status !== lastStatus) {
			lastStatus = health.status;
			onHealthChange(health);
		}
	};

	return {
		start: () => {
			if (timerId) return;
			poll(); // Initial check
			timerId = setInterval(poll, interval);
		},
		stop: () => {
			if (timerId) {
				clearInterval(timerId);
				timerId = null;
			}
		}
	};
}

// Export service object for convenience
export const healthService = {
	check: checkHealth,
	getStatus: getHealthStatus,
	createPoller: createHealthPoller
};

export default healthService;
