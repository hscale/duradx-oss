<script lang="ts">
	import { browser } from '$app/environment';
	import StatusCounts from '$components/dashboard/StatusCounts.svelte';
	import RecentWorkflows from '$components/dashboard/RecentWorkflows.svelte';
	import QuickStats from '$components/dashboard/QuickStats.svelte';
	import Card from '$holocene/Card.svelte';
	import Button from '$holocene/Button.svelte';
	import { healthStore } from '$stores/health.svelte';
	import { workflowService } from '$services/workflow';
	import type { WorkflowStatus } from '$api/types';
	import type { Workflow } from '$types/workflow';

	interface StatusCount {
		status: WorkflowStatus;
		count: number;
	}

	let loading = $state(true);
	let statusCounts = $state<StatusCount[]>([]);
	let recentWorkflows = $state<Workflow[]>([]);

	const quickStats = $derived([
		{
			label: 'Active Workflows',
			value: statusCounts.find((c) => c.status === 'RUNNING')?.count ?? 0,
			icon: 'M13 10V3L4 14h7v7l9-11h-7z',
			href: '/workflows?status=RUNNING'
		},
		{
			label: 'Queued',
			value:
				(statusCounts.find((c) => c.status === 'ENQUEUED')?.count ?? 0) +
				(statusCounts.find((c) => c.status === 'PENDING')?.count ?? 0),
			icon: 'M19 11H5m14 0a2 2 0 012 2v6a2 2 0 01-2 2H5a2 2 0 01-2-2v-6a2 2 0 012-2m14 0V9a2 2 0 00-2-2M5 11V9a2 2 0 012-2m0 0V5a2 2 0 012-2h6a2 2 0 012 2v2M7 7h10',
			href: '/workflows?status=ENQUEUED'
		},
		{
			label: 'Failed',
			value: statusCounts.find((c) => c.status === 'ERROR')?.count ?? 0,
			icon: 'M12 9v2m0 4h.01m-6.938 4h13.856c1.54 0 2.502-1.667 1.732-3L13.732 4c-.77-1.333-2.694-1.333-3.464 0L3.34 16c-.77 1.333.192 3 1.732 3z',
			href: '/workflows?status=ERROR'
		},
		{
			label: 'Succeeded',
			value: statusCounts.find((c) => c.status === 'SUCCESS')?.count ?? 0,
			icon: 'M9 12l2 2 4-4m6 2a9 9 0 11-18 0 9 9 0 0118 0z',
			href: '/workflows?status=SUCCESS'
		}
	]);

	const totalWorkflows = $derived(statusCounts.reduce((sum, c) => sum + c.count, 0));

	let pollTimer: ReturnType<typeof setTimeout> | null = null;

	async function pollDashboard(): Promise<void> {
		await loadDashboard();
		pollTimer = setTimeout(pollDashboard, 10000);
	}

	$effect(() => {
		if (!browser) return;
		pollDashboard();
		return () => {
			if (pollTimer) clearTimeout(pollTimer);
		};
	});

	async function loadDashboard(): Promise<void> {
		loading = true;
		try {
			const [counts, recent] = await Promise.all([
				workflowService.getCounts(),
				workflowService.getRecent(30)
			]);

			statusCounts = (Object.entries(counts) as [WorkflowStatus, number][]).map(
				([status, count]) => ({ status, count })
			);

			// Filter out internal queue workflows and take the first 10
			recentWorkflows = recent
				.filter((w) => w.queueName !== '_duradx_internal')
				.slice(0, 10);
		} catch {
			// healthStore will reflect connection status
		} finally {
			loading = false;
		}
	}

	async function handleTriggerRecovery(): Promise<void> {
		try {
			const recovered = await healthStore.triggerRecovery();
			console.log('Recovered workflows:', recovered);
		} catch (error) {
			console.error('Recovery failed:', error);
		}
	}
</script>

<svelte:head>
	<title>Dashboard - DuraDX Console</title>
</svelte:head>

<div class="space-y-6">
	<!-- Page Header -->
	<div class="flex items-center justify-between">
		<div>
			<h1 class="text-2xl font-bold text-gray-900 dark:text-gray-100">Dashboard</h1>
			<p class="mt-1 text-sm text-gray-500 dark:text-gray-400">
				Overview of your DuraDX workflow system
			</p>
		</div>
		<div class="flex items-center gap-3">
			<div class="flex items-center gap-2">
				<span
					class="h-2.5 w-2.5 rounded-full {healthStore.isHealthy
						? 'bg-green-500'
						: healthStore.isUnhealthy
							? 'bg-red-500'
							: 'bg-gray-400'}"
				></span>
				<span class="text-sm text-gray-600 dark:text-gray-400">
					{healthStore.isHealthy ? 'Connected' : healthStore.isUnhealthy ? 'Disconnected' : 'Unknown'}
				</span>
			</div>
			<Button variant="secondary" size="sm" onclick={handleTriggerRecovery}>
				<svg
					class="mr-1.5 h-4 w-4"
					xmlns="http://www.w3.org/2000/svg"
					fill="none"
					viewBox="0 0 24 24"
					stroke="currentColor"
					stroke-width="2"
				>
					<path
						stroke-linecap="round"
						stroke-linejoin="round"
						d="M4 4v5h.582m15.356 2A8.001 8.001 0 004.582 9m0 0H9m11 11v-5h-.581m0 0a8.003 8.003 0 01-15.357-2m15.357 2H15"
					/>
				</svg>
				Trigger Recovery
			</Button>
		</div>
	</div>

	<!-- Quick Stats -->
	<QuickStats stats={quickStats} {loading} />

	<!-- Status Counts -->
	<StatusCounts counts={statusCounts} total={totalWorkflows} {loading} />

	<!-- Recent Workflows -->
	<div class="grid gap-6 lg:grid-cols-3">
		<div class="lg:col-span-2">
			<RecentWorkflows workflows={recentWorkflows} {loading} limit={10} />
		</div>

		<!-- Quick Actions -->
		<div class="space-y-4">
			<h2 class="text-lg font-semibold text-gray-900 dark:text-gray-100">Quick Actions</h2>
			<Card padding="md">
				<div class="space-y-3">
					<a
						href="/workflows"
						class="flex items-center gap-3 rounded-lg p-3 transition-colors hover:bg-gray-50 dark:hover:bg-gray-700/50"
					>
						<div
							class="flex h-10 w-10 items-center justify-center rounded-lg bg-violet-100 dark:bg-violet-900/30"
						>
							<svg
								class="h-5 w-5 text-violet-600 dark:text-violet-400"
								xmlns="http://www.w3.org/2000/svg"
								fill="none"
								viewBox="0 0 24 24"
								stroke="currentColor"
								stroke-width="2"
							>
								<path
									stroke-linecap="round"
									stroke-linejoin="round"
									d="M9 5H7a2 2 0 00-2 2v12a2 2 0 002 2h10a2 2 0 002-2V7a2 2 0 00-2-2h-2M9 5a2 2 0 002 2h2a2 2 0 002-2M9 5a2 2 0 012-2h2a2 2 0 012 2"
								/>
							</svg>
						</div>
						<div>
							<p class="text-sm font-medium text-gray-900 dark:text-gray-100">View All Workflows</p>
							<p class="text-xs text-gray-500 dark:text-gray-400">Browse and filter workflows</p>
						</div>
					</a>

					<a
						href="/queues"
						class="flex items-center gap-3 rounded-lg p-3 transition-colors hover:bg-gray-50 dark:hover:bg-gray-700/50"
					>
						<div
							class="flex h-10 w-10 items-center justify-center rounded-lg bg-green-100 dark:bg-green-900/30"
						>
							<svg
								class="h-5 w-5 text-green-600 dark:text-green-400"
								xmlns="http://www.w3.org/2000/svg"
								fill="none"
								viewBox="0 0 24 24"
								stroke="currentColor"
								stroke-width="2"
							>
								<path
									stroke-linecap="round"
									stroke-linejoin="round"
									d="M19 11H5m14 0a2 2 0 012 2v6a2 2 0 01-2 2H5a2 2 0 01-2-2v-6a2 2 0 012-2m14 0V9a2 2 0 00-2-2M5 11V9a2 2 0 012-2m0 0V5a2 2 0 012-2h6a2 2 0 012 2v2M7 7h10"
								/>
							</svg>
						</div>
						<div>
							<p class="text-sm font-medium text-gray-900 dark:text-gray-100">Manage Queues</p>
							<p class="text-xs text-gray-500 dark:text-gray-400">View queue status and depth</p>
						</div>
					</a>

					<a
						href="/settings"
						class="flex items-center gap-3 rounded-lg p-3 transition-colors hover:bg-gray-50 dark:hover:bg-gray-700/50"
					>
						<div
							class="flex h-10 w-10 items-center justify-center rounded-lg bg-purple-100 dark:bg-purple-900/30"
						>
							<svg
								class="h-5 w-5 text-purple-600 dark:text-purple-400"
								xmlns="http://www.w3.org/2000/svg"
								fill="none"
								viewBox="0 0 24 24"
								stroke="currentColor"
								stroke-width="2"
							>
								<path
									stroke-linecap="round"
									stroke-linejoin="round"
									d="M10.325 4.317c.426-1.756 2.924-1.756 3.35 0a1.724 1.724 0 002.573 1.066c1.543-.94 3.31.826 2.37 2.37a1.724 1.724 0 001.065 2.572c1.756.426 1.756 2.924 0 3.35a1.724 1.724 0 00-1.066 2.573c.94 1.543-.826 3.31-2.37 2.37a1.724 1.724 0 00-2.572 1.065c-.426 1.756-2.924 1.756-3.35 0a1.724 1.724 0 00-2.573-1.066c-1.543.94-3.31-.826-2.37-2.37a1.724 1.724 0 00-1.065-2.572c-1.756-.426-1.756-2.924 0-3.35a1.724 1.724 0 001.066-2.573c-.94-1.543.826-3.31 2.37-2.37.996.608 2.296.07 2.572-1.065z"
								/>
								<path
									stroke-linecap="round"
									stroke-linejoin="round"
									d="M15 12a3 3 0 11-6 0 3 3 0 016 0z"
								/>
							</svg>
						</div>
						<div>
							<p class="text-sm font-medium text-gray-900 dark:text-gray-100">Settings</p>
							<p class="text-xs text-gray-500 dark:text-gray-400">Configure console preferences</p>
						</div>
					</a>
				</div>
			</Card>
		</div>
	</div>
</div>