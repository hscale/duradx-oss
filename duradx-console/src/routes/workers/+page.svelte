<script lang="ts">
	import { browser } from '$app/environment';
	import Card from '$holocene/Card.svelte';
	import Badge from '$holocene/Badge.svelte';
	import Skeleton from '$holocene/Skeleton.svelte';
	import EmptyState from '$components/common/EmptyState.svelte';
	import Timestamp from '$components/common/Timestamp.svelte';
	import { workerService } from '$services/workers';
	import { healthStore } from '$stores/health.svelte';
	import type { WorkerInfo } from '$api/types';
	import { api } from '$api/client';

	interface ExecutorInfo {
		executor_id: string;
		application_version: string;
		registered_workflows: number;
		registered_queues: string[];
		registered_schedules: number;
	}

	let loading = $state(true);
	let error = $state<string | null>(null);
	let workers = $state<WorkerInfo[]>([]);
	let executorInfo = $state<ExecutorInfo | null>(null);
	let selectedWorkerId = $state<string | null>(null);
	let pollTimer: ReturnType<typeof setInterval> | null = null;

	async function fetchWorkers(silent = false): Promise<void> {
		if (!silent) loading = true;
		error = null;
		try {
			const [workerList, healthData] = await Promise.all([
				workerService.list().catch(() => [] as WorkerInfo[]),
				api.get<ExecutorInfo & { status: string }>('/duradx-healthz').catch(() => null)
			]);
			workers = workerList;
			if (healthData) {
				executorInfo = {
					executor_id: healthData.executor_id ?? 'unknown',
					application_version: healthData.application_version ?? 'unknown',
					registered_workflows: healthData.registered_workflows ?? 0,
					registered_queues: healthData.registered_queues ?? [],
					registered_schedules: healthData.registered_schedules ?? 0
				};
			}
		} catch (e) {
			error = e instanceof Error ? e.message : 'Failed to load workers';
		} finally {
			if (!silent) loading = false;
		}
	}

	$effect(() => {
		if (!browser) return;
		fetchWorkers();
		pollTimer = setInterval(() => fetchWorkers(true), 10000);
		return () => {
			if (pollTimer) clearInterval(pollTimer);
		};
	});

	// formatRelativeTime removed — use <Timestamp> component instead

	function parseCapabilities(raw: string): string[] {
		try {
			const parsed = JSON.parse(raw);
			return Array.isArray(parsed) ? parsed : [];
		} catch {
			return raw ? [raw] : [];
		}
	}

	function statusColor(status: string): { dot: string; badge: string; text: string } {
		switch (status) {
			case 'active':
				return {
					dot: 'bg-green-500',
					badge: 'bg-green-100 text-green-700 dark:bg-green-900/30 dark:text-green-400',
					text: 'Active'
				};
			case 'draining':
				return {
					dot: 'bg-yellow-500',
					badge: 'bg-yellow-100 text-yellow-700 dark:bg-yellow-900/30 dark:text-yellow-400',
					text: 'Draining'
				};
			case 'dead':
				return {
					dot: 'bg-red-500',
					badge: 'bg-red-100 text-red-700 dark:bg-red-900/30 dark:text-red-400',
					text: 'Dead'
				};
			default:
				return {
					dot: 'bg-gray-400',
					badge: 'bg-gray-100 text-gray-700 dark:bg-gray-800 dark:text-gray-400',
					text: status
				};
		}
	}

	function utilizationPercent(w: WorkerInfo): number {
		if (w.max_concurrency <= 0) return 0;
		return Math.min(100, Math.round((w.current_load / w.max_concurrency) * 100));
	}

	function utilizationBarColor(pct: number): string {
		if (pct >= 90) return 'bg-red-500';
		if (pct >= 70) return 'bg-yellow-500';
		return 'bg-green-500';
	}

	const activeWorkers = $derived(workers.filter((w) => w.status === 'active'));
	const totalCapacity = $derived(workers.reduce((sum, w) => sum + w.max_concurrency, 0));
	const selectedDetail = $derived(workers.find((w) => w.worker_id === selectedWorkerId) ?? null);
</script>

<svelte:head>
	<title>Workers - DuraDX Console</title>
</svelte:head>

<div class="space-y-6">
	<!-- Header -->
	<div class="flex items-center justify-between">
		<div>
			<h1 class="text-2xl font-bold text-gray-900 dark:text-gray-100">Workers</h1>
			<p class="mt-1 text-sm text-gray-500 dark:text-gray-400">
				Registered worker instances and their status
			</p>
		</div>
		<button
			type="button"
			class="rounded-md border border-gray-200 p-2 text-gray-400 transition-colors hover:bg-gray-50 hover:text-gray-600 dark:border-gray-700 dark:hover:bg-gray-800 dark:hover:text-gray-300"
			onclick={() => fetchWorkers()}
			title="Refresh"
		>
			<svg class="h-4 w-4" xmlns="http://www.w3.org/2000/svg" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2">
				<path stroke-linecap="round" stroke-linejoin="round" d="M4 4v5h.582m15.356 2A8.001 8.001 0 004.582 9m0 0H9m11 11v-5h-.581m0 0a8.003 8.003 0 01-15.357-2m15.357 2H15" />
			</svg>
		</button>
	</div>

	{#if loading}
		<div class="grid gap-4 sm:grid-cols-3">
			{#each Array(3) as _}
				<Skeleton variant="rectangular" height="80px" />
			{/each}
		</div>
		<div class="grid gap-4 sm:grid-cols-2 lg:grid-cols-3">
			{#each Array(3) as _}
				<Skeleton variant="rectangular" height="200px" />
			{/each}
		</div>
	{:else if error}
		<Card>
			<div class="py-12 text-center">
				<p class="text-red-500 dark:text-red-400">{error}</p>
				<button
					type="button"
					class="mt-3 text-sm text-violet-600 hover:underline dark:text-violet-400"
					onclick={() => fetchWorkers()}
				>
					Retry
				</button>
			</div>
		</Card>
	{:else if workers.length === 0}
		<!-- No distributed workers — show the executor as the active instance -->
		{#if executorInfo}
			<div class="grid grid-cols-2 gap-4 sm:grid-cols-4">
				<Card padding="md">
					<p class="text-xs text-gray-500 dark:text-gray-400">Executor</p>
					<p class="mt-1 font-mono text-lg font-bold text-gray-900 dark:text-white">{executorInfo.executor_id}</p>
				</Card>
				<Card padding="md">
					<p class="text-xs text-gray-500 dark:text-gray-400">Version</p>
					<p class="mt-1 font-mono text-sm font-bold text-gray-900 dark:text-white" title={executorInfo.application_version}>
						{executorInfo.application_version.length > 12 ? executorInfo.application_version.slice(0, 12) + '...' : executorInfo.application_version}
					</p>
				</Card>
				<Card padding="md">
					<p class="text-xs text-gray-500 dark:text-gray-400">Workflows</p>
					<p class="mt-1 text-3xl font-bold text-gray-900 dark:text-white">{executorInfo.registered_workflows}</p>
				</Card>
				<Card padding="md">
					<p class="text-xs text-gray-500 dark:text-gray-400">Schedules</p>
					<p class="mt-1 text-3xl font-bold text-gray-900 dark:text-white">{executorInfo.registered_schedules}</p>
				</Card>
			</div>

			<Card>
				<div class="flex items-center gap-3 mb-4">
					<span class="relative flex h-3 w-3">
						<span class="absolute inline-flex h-full w-full animate-ping rounded-full bg-green-400 opacity-75"></span>
						<span class="relative inline-flex h-3 w-3 rounded-full bg-green-500"></span>
					</span>
					<h3 class="text-lg font-semibold text-gray-900 dark:text-white">Single-Executor Mode</h3>
					<Badge variant="success" size="sm">Running</Badge>
				</div>
				<p class="text-sm text-gray-500 dark:text-gray-400 mb-4">
					This DuraDX instance runs as a single executor processing all queues. No distributed workers are registered.
				</p>

				{#if executorInfo.registered_queues.length > 0}
					<div>
						<p class="text-xs font-medium text-gray-500 dark:text-gray-400 mb-2">Registered Queues</p>
						<div class="flex flex-wrap gap-2">
							{#each executorInfo.registered_queues as q}
								<a
									href="/queues/{q}"
									class="rounded-lg bg-violet-50 px-3 py-1 text-sm font-medium text-violet-700 hover:bg-violet-100 dark:bg-violet-900/30 dark:text-violet-300 dark:hover:bg-violet-900/50"
								>
									{q}
								</a>
							{/each}
						</div>
					</div>
				{/if}
			</Card>
		{:else}
			<Card>
				<EmptyState
					title="No workers found"
					description="Unable to connect to the server."
					actionLabel="Refresh"
					onaction={() => fetchWorkers()}
				/>
			</Card>
		{/if}
	{:else}
		<!-- Summary cards -->
		<div class="grid grid-cols-3 gap-4">
			<Card padding="md">
				<p class="text-xs text-gray-500 dark:text-gray-400">Total Workers</p>
				<p class="mt-1 text-3xl font-bold text-gray-900 dark:text-white">{workers.length}</p>
			</Card>
			<Card padding="md">
				<p class="text-xs text-green-600 dark:text-green-400">Active Workers</p>
				<p class="mt-1 text-3xl font-bold text-green-700 dark:text-green-300">{activeWorkers.length}</p>
			</Card>
			<Card padding="md">
				<p class="text-xs text-gray-500 dark:text-gray-400">Total Capacity</p>
				<p class="mt-1 text-3xl font-bold text-gray-900 dark:text-white">{totalCapacity}</p>
			</Card>
		</div>

		<!-- Worker cards grid + detail panel -->
		<div class="grid gap-6 lg:grid-cols-3">
			<!-- Cards list -->
			<div class="space-y-3 {selectedDetail ? 'lg:col-span-1' : 'lg:col-span-3'}">
				{#each workers as worker (worker.worker_id)}
					{@const sc = statusColor(worker.status)}
					{@const pct = utilizationPercent(worker)}
					{@const caps = parseCapabilities(worker.capabilities)}
					<button
						type="button"
						class="w-full rounded-xl border text-left transition-all {selectedWorkerId === worker.worker_id
							? 'border-violet-500 bg-violet-50 dark:border-violet-400 dark:bg-violet-900/20'
							: 'border-gray-200 bg-white hover:border-gray-300 hover:shadow-sm dark:border-gray-700 dark:bg-gray-800 dark:hover:border-gray-600'}"
						onclick={() => selectedWorkerId = selectedWorkerId === worker.worker_id ? null : worker.worker_id}
					>
						<div class="p-4">
							<!-- Top row: ID + status + heartbeat -->
							<div class="flex items-center justify-between">
								<div class="flex items-center gap-2">
									{#if worker.status === 'active'}
										<span class="relative flex h-2.5 w-2.5">
											<span class="absolute inline-flex h-full w-full animate-ping rounded-full bg-green-400 opacity-75"></span>
											<span class="relative inline-flex h-2.5 w-2.5 rounded-full {sc.dot}"></span>
										</span>
									{:else}
										<span class="h-2.5 w-2.5 rounded-full {sc.dot}"></span>
									{/if}
									<span class="font-mono text-sm font-semibold text-gray-900 dark:text-white">{worker.worker_id}</span>
								</div>
								<div class="flex items-center gap-2">
									<span class="rounded-full px-2 py-0.5 text-xs font-medium {sc.badge}">{sc.text}</span>
									<span class="text-xs text-gray-400"><Timestamp date={worker.last_heartbeat} format="relative" compact /></span>
								</div>
							</div>

							<!-- Worker type -->
							<p class="mt-1 text-xs text-gray-500 dark:text-gray-400">{worker.worker_type}</p>

							<!-- Utilization bar -->
							<div class="mt-3">
								<div class="flex items-center justify-between text-xs text-gray-500 dark:text-gray-400">
									<span>Load: {worker.current_load} / {worker.max_concurrency}</span>
									<span>{pct}%</span>
								</div>
								<div class="mt-1 h-2 w-full overflow-hidden rounded-full bg-gray-200 dark:bg-gray-700">
									<div
										class="h-full rounded-full transition-all {utilizationBarColor(pct)}"
										style="width: {pct}%"
									></div>
								</div>
							</div>

							<!-- Capabilities tags -->
							{#if caps.length > 0}
								<div class="mt-3 flex flex-wrap gap-1.5">
									{#each caps as cap}
										<span class="rounded-md bg-gray-100 px-2 py-0.5 text-xs text-gray-600 dark:bg-gray-700 dark:text-gray-300">
											{cap}
										</span>
									{/each}
								</div>
							{/if}
						</div>
					</button>
				{/each}
			</div>

			<!-- Detail panel -->
			{#if selectedDetail}
				{@const sc = statusColor(selectedDetail.status)}
				{@const pct = utilizationPercent(selectedDetail)}
				{@const caps = parseCapabilities(selectedDetail.capabilities)}
				<div class="lg:col-span-2">
					<Card>
						{#snippet header()}
							<div class="flex items-center justify-between">
								<div class="flex items-center gap-3">
									<h3 class="font-mono text-base font-semibold text-gray-900 dark:text-white">
										{selectedDetail.worker_id}
									</h3>
									<span class="rounded-full px-2 py-0.5 text-xs font-medium {sc.badge}">{sc.text}</span>
								</div>
								<button
									type="button"
									class="text-gray-400 hover:text-gray-600 dark:hover:text-gray-300"
									onclick={() => selectedWorkerId = null}
									aria-label="Close"
								>
									<svg class="h-4 w-4" xmlns="http://www.w3.org/2000/svg" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2">
										<path stroke-linecap="round" stroke-linejoin="round" d="M6 18L18 6M6 6l12 12" />
									</svg>
								</button>
							</div>
						{/snippet}

						<div class="space-y-5">
							<!-- Properties grid -->
							<div class="grid grid-cols-2 gap-4 sm:grid-cols-3">
								<div>
									<p class="text-xs text-gray-500 dark:text-gray-400">Worker Type</p>
									<p class="mt-0.5 text-sm font-medium text-gray-900 dark:text-white">{selectedDetail.worker_type}</p>
								</div>
								<div>
									<p class="text-xs text-gray-500 dark:text-gray-400">Last Heartbeat</p>
									<p class="mt-0.5 text-sm font-medium text-gray-900 dark:text-white"><Timestamp date={selectedDetail.last_heartbeat} format="relative" compact /></p>
								</div>
								<div>
									<p class="text-xs text-gray-500 dark:text-gray-400">Status</p>
									<p class="mt-0.5">
										<span class="rounded-full px-2 py-0.5 text-xs font-medium {sc.badge}">{sc.text}</span>
									</p>
								</div>
							</div>

							<!-- Utilization -->
							<div>
								<h4 class="mb-2 text-sm font-medium text-gray-700 dark:text-gray-300">Utilization</h4>
								<div class="rounded-lg bg-gray-50 p-4 dark:bg-gray-800/50">
									<div class="flex items-center justify-between text-sm">
										<span class="text-gray-600 dark:text-gray-400">Current Load</span>
										<span class="font-mono font-semibold text-gray-900 dark:text-white">{selectedDetail.current_load} / {selectedDetail.max_concurrency}</span>
									</div>
									<div class="mt-2 h-3 w-full overflow-hidden rounded-full bg-gray-200 dark:bg-gray-700">
										<div
											class="h-full rounded-full transition-all {utilizationBarColor(pct)}"
											style="width: {pct}%"
										></div>
									</div>
									<p class="mt-1 text-right text-xs text-gray-500 dark:text-gray-400">{pct}% utilized</p>
								</div>
							</div>

							<!-- Capabilities -->
							{#if caps.length > 0}
								<div>
									<h4 class="mb-2 text-sm font-medium text-gray-700 dark:text-gray-300">Capabilities</h4>
									<div class="flex flex-wrap gap-2">
										{#each caps as cap}
											<span class="rounded-lg bg-violet-50 px-3 py-1 text-sm font-medium text-violet-700 dark:bg-violet-900/30 dark:text-violet-300">
												{cap}
											</span>
										{/each}
									</div>
								</div>
							{/if}
						</div>
					</Card>
				</div>
			{/if}
		</div>
	{/if}
</div>
