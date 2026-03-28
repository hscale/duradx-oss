<script lang="ts">
	import { browser } from '$app/environment';
	import RecoveryPanel from '$components/admin/RecoveryPanel.svelte';
	import GlobalTimeoutPanel from '$components/admin/GlobalTimeoutPanel.svelte';
	import GarbageCollectPanel from '$components/admin/GarbageCollectPanel.svelte';
	import DeactivatePanel from '$components/admin/DeactivatePanel.svelte';
	import Card from '$holocene/Card.svelte';
	import Badge from '$holocene/Badge.svelte';
	import { api } from '$api/client';
	import { workflowService } from '$services/workflow';
	import type { Workflow } from '$types/workflow';

	interface SystemInfo {
		status: string;
		executor_id: string;
		application_version: string;
		registered_workflows: number;
		registered_queues: string[];
		registered_schedules: number;
	}

	let systemInfo = $state<SystemInfo | null>(null);
	let dlqWorkflows = $state<Workflow[]>([]);
	let errorCount = $state(0);
	let pendingCount = $state(0);
	let loading = $state(true);

	async function fetchAdminData(): Promise<void> {
		try {
			const [health, workflows] = await Promise.all([
				api.get<SystemInfo>('/duradx-healthz').catch(() => null),
				workflowService.list({
					limit: 500,
					sort_desc: true,
					load_input: false,
					load_output: false,
					exclude_queue_names: ['_duradx_internal']
				}).catch(() => [] as Workflow[])
			]);

			systemInfo = health;
			dlqWorkflows = workflows.filter(
				(w) => w.status === 'MAX_RECOVERY_ATTEMPTS_EXCEEDED' || w.status === 'ERROR'
			);
			errorCount = workflows.filter((w) => w.status === 'ERROR').length;
			pendingCount = workflows.filter(
				(w) => w.status === 'PENDING' || w.status === 'ENQUEUED'
			).length;
		} catch {
			// ignore
		} finally {
			loading = false;
		}
	}

	let pollTimer: ReturnType<typeof setInterval> | null = null;

	$effect(() => {
		if (!browser) return;
		fetchAdminData();
		pollTimer = setInterval(() => fetchAdminData(), 15000);
		return () => {
			if (pollTimer) clearInterval(pollTimer);
		};
	});

	async function handleResumeDlq(workflowId: string): Promise<void> {
		try {
			await workflowService.resume(workflowId);
			await fetchAdminData();
		} catch {
			// toast would be nice
		}
	}
</script>

<svelte:head>
	<title>Admin - DuraDX Console</title>
</svelte:head>

<div class="space-y-6">
	<div>
		<h1 class="text-2xl font-bold text-gray-900 dark:text-gray-100">Admin</h1>
		<p class="mt-1 text-sm text-gray-500 dark:text-gray-400">
			System management and maintenance operations
		</p>
	</div>

	<!-- System Overview -->
	{#if systemInfo}
		<div class="grid grid-cols-2 gap-4 sm:grid-cols-4 lg:grid-cols-6">
			<Card padding="md">
				<p class="text-xs text-gray-500 dark:text-gray-400">Status</p>
				<div class="mt-1 flex items-center gap-2">
					<span class="relative flex h-2.5 w-2.5">
						<span class="absolute inline-flex h-full w-full animate-ping rounded-full bg-green-400 opacity-75"></span>
						<span class="relative inline-flex h-2.5 w-2.5 rounded-full bg-green-500"></span>
					</span>
					<span class="text-sm font-bold text-green-700 dark:text-green-300">Healthy</span>
				</div>
			</Card>
			<Card padding="md">
				<p class="text-xs text-gray-500 dark:text-gray-400">Executor</p>
				<p class="mt-1 font-mono text-sm font-bold text-gray-900 dark:text-white">{systemInfo.executor_id}</p>
			</Card>
			<Card padding="md">
				<p class="text-xs text-gray-500 dark:text-gray-400">Workflows</p>
				<p class="mt-1 text-2xl font-bold text-gray-900 dark:text-white">{systemInfo.registered_workflows}</p>
			</Card>
			<Card padding="md">
				<p class="text-xs text-gray-500 dark:text-gray-400">Schedules</p>
				<p class="mt-1 text-2xl font-bold text-gray-900 dark:text-white">{systemInfo.registered_schedules}</p>
			</Card>
			<Card padding="md">
				<p class="text-xs text-gray-500 dark:text-gray-400">Pending</p>
				<p class="mt-1 text-2xl font-bold {pendingCount > 0 ? 'text-yellow-600 dark:text-yellow-400' : 'text-gray-900 dark:text-white'}">{pendingCount}</p>
			</Card>
			<Card padding="md">
				<p class="text-xs text-gray-500 dark:text-gray-400">Errors</p>
				<p class="mt-1 text-2xl font-bold {errorCount > 0 ? 'text-red-600 dark:text-red-400' : 'text-gray-900 dark:text-white'}">{errorCount}</p>
			</Card>
		</div>
	{/if}

	<!-- Dead Letter Queue -->
	{#if dlqWorkflows.length > 0}
		<Card>
			{#snippet header()}
				<div class="flex items-center gap-3">
					<h2 class="text-lg font-semibold text-red-600 dark:text-red-400">Failed Workflows</h2>
					<Badge variant="error" size="sm">{dlqWorkflows.length}</Badge>
				</div>
			{/snippet}
			<div class="divide-y divide-gray-100 dark:divide-gray-800">
				{#each dlqWorkflows.slice(0, 10) as wf (wf.workflowId)}
					<div class="flex items-center justify-between px-1 py-3">
						<div class="min-w-0 flex-1">
							<a
								href="/workflows/{wf.workflowId}"
								class="text-sm font-medium text-violet-600 hover:underline dark:text-violet-400"
							>
								{wf.workflowName}
							</a>
							<p class="truncate font-mono text-xs text-gray-500 dark:text-gray-400">
								{wf.workflowId.slice(0, 20)}... &middot; {wf.queueName ?? 'default'}
							</p>
						</div>
						<div class="flex items-center gap-2">
							<Badge variant={wf.status === 'MAX_RECOVERY_ATTEMPTS_EXCEEDED' ? 'warning' : 'error'} size="sm">
								{wf.status === 'MAX_RECOVERY_ATTEMPTS_EXCEEDED' ? 'DLQ' : 'Error'}
							</Badge>
							<button
								type="button"
								class="rounded-md border border-violet-300 px-2 py-1 text-xs font-medium text-violet-700 hover:bg-violet-50 dark:border-violet-700 dark:text-violet-400 dark:hover:bg-violet-900/20"
								onclick={() => handleResumeDlq(wf.workflowId)}
							>
								Resume
							</button>
						</div>
					</div>
				{/each}
				{#if dlqWorkflows.length > 10}
					<div class="py-2 text-center">
						<a href="/workflows?status=ERROR" class="text-sm text-violet-600 hover:underline dark:text-violet-400">
							View all {dlqWorkflows.length} failed workflows
						</a>
					</div>
				{/if}
			</div>
		</Card>
	{/if}

	<!-- Operations Grid -->
	<div class="grid gap-6 lg:grid-cols-2">
		<RecoveryPanel />
		<GlobalTimeoutPanel />
		<GarbageCollectPanel />
		<DeactivatePanel />
	</div>
</div>
