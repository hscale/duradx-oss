/**
 * DuraDX Console - Health Store
 *
 * Connection status tracking with polling support
 */

import { browser } from '$app/environment';
import type { SystemHealth, HealthStatus } from '$types/common';
import { healthService } from '$services/health';
import { adminService } from '$services/admin';

const DEFAULT_POLL_INTERVAL = 30000; // 30 seconds

function createHealthStore() {
	let health = $state<SystemHealth>({
		status: 'unknown',
		lastChecked: null,
		error: null
	});

	let polling = $state(false);
	let pollInterval = $state(DEFAULT_POLL_INTERVAL);
	let timerId: ReturnType<typeof setInterval> | null = null;

	async function check(): Promise<HealthStatus> {
		try {
			const result = await healthService.getStatus();
			health = result;
			return result.status;
		} catch (error) {
			health = {
				status: 'unhealthy',
				lastChecked: new Date(),
				error: error instanceof Error ? error.message : 'Unknown error'
			};
			return 'unhealthy';
		}
	}

	function startPolling(interval?: number): void {
		if (!browser) return;
		if (timerId) return;

		if (interval !== undefined) {
			pollInterval = interval;
		}

		polling = true;
		check(); // Initial check

		timerId = setInterval(check, pollInterval);
	}

	function stopPolling(): void {
		if (timerId) {
			clearInterval(timerId);
			timerId = null;
		}
		polling = false;
	}

	function setPollingInterval(interval: number): void {
		pollInterval = Math.max(5000, interval); // Minimum 5 seconds

		// Restart polling if currently active
		if (polling) {
			stopPolling();
			startPolling(pollInterval);
		}
	}

	async function triggerRecovery(executorIds?: string[]): Promise<string[]> {
		return adminService.triggerRecovery(executorIds ?? []);
	}

	return {
		get health() {
			return health;
		},

		get status() {
			return health.status;
		},

		get isHealthy() {
			return health.status === 'healthy';
		},

		get isUnhealthy() {
			return health.status === 'unhealthy';
		},

		get isUnknown() {
			return health.status === 'unknown';
		},

		get lastChecked() {
			return health.lastChecked;
		},

		get error() {
			return health.error;
		},

		get isConnected() {
			return health.status === 'healthy';
		},

		get lastCheck() {
			return health.lastChecked;
		},

		get polling() {
			return polling;
		},

		get pollInterval() {
			return pollInterval;
		},

		check,
		startPolling,
		stopPolling,
		setPollingInterval,
		triggerRecovery
	};
}

export const healthStore = createHealthStore();
export default healthStore;