<script lang="ts">
	import { page } from '$app/state';
	import { browser } from '$app/environment';
	import { goto } from '$app/navigation';
	import WorkflowTable from '$components/workflow/WorkflowTable.svelte';
	import Card from '$holocene/Card.svelte';
	import Badge from '$holocene/Badge.svelte';
	import Skeleton from '$holocene/Skeleton.svelte';
	import { queueService } from '$services/queue';
	import { workflowService } from '$services/workflow';
	import type { Queue } from '$types/queue';
	import type { Workflow } from '$types/workflow';
	import type { WorkflowStatus } from '$api/types';

	const queueName = $derived(page.params.name);

	let queue = $state<Queue | null>(null);
	let workflows = $state<Workflow[]>([]);
	let loading = $state(true);
	let error = $state<string | null>(null);
	let activeTab = $state<WorkflowStatus | 'all'>('all');
	let pollTimer: ReturnType<typeof setTimeout> | null = null;
	let actionProgress = $state<string | null>(null);
	let actionError = $state<string | null>(null);

	async function fetchData(name: string, silent = false): Promise<void> {
		if (!silent) loading = true;
		error = null;
		try {
			const [q, wfs] = await Promise.all([
				queueService.get(name),
				workflowService.list({
					queue_name: name,
					limit: 200,
					sort_desc: true,
					load_input: false,
					load_output: false
				})
			]);
			queue = q;
			workflows = wfs;

			const hasActive = wfs.some(
				(w) => w.status === 'RUNNING' || w.status === 'PENDING' || w.status === 'ENQUEUED'
			);
			// Poll faster (4s) when active workflows exist, slower (15s) otherwise
			const interval = hasActive ? 4000 : 15000;
			pollTimer = setTimeout(() => fetchData(name, true), interval);
		} catch (e) {
			error = e instanceof Error ? e.message : 'Failed to load queue';
		} finally {
			if (!silent) loading = false;
		}
	}

	$effect(() => {
		if (browser && queueName) {
			fetchData(queueName);
		}
		return () => {
			if (pollTimer) clearTimeout(pollTimer);
		};
	});

	const counts = $derived.by(() => {
		const c: Record<string, number> = {
			all: workflows.length,
			RUNNING: 0,
			PENDING: 0,
			ENQUEUED: 0,
			SUCCESS: 0,
			ERROR: 0,
			CANCELLED: 0,
			RETRYING: 0
		};
		for (const w of workflows) {
			c[w.status] = (c[w.status] ?? 0) + 1;
		}
		return c;
	});

	const activeCount = $derived(
		(counts['RUNNING'] ?? 0) + (counts['PENDING'] ?? 0) + (counts['ENQUEUED'] ?? 0)
	);

	const filteredWorkflows = $derived(
		activeTab === 'all' ? workflows : workflows.filter((w) => w.status === activeTab)
	);

	const statusTabs: { id: WorkflowStatus | 'all'; label: string; color?: string }[] = [
		{ id: 'all', label: 'All' },
		{ id: 'RUNNING', label: 'Running', color: 'text-cyan-600 dark:text-cyan-400' },
		{ id: 'PENDING', label: 'Pending', color: 'text-gray-600 dark:text-gray-400' },
		{ id: 'ERROR', label: 'Error', color: 'text-red-600 dark:text-red-400' },
		{ id: 'SUCCESS', label: 'Success', color: 'text-green-600 dark:text-green-400' },
		{ id: 'CANCELLED', label: 'Cancelled', color: 'text-orange-600 dark:text-orange-400' }
	];

	function handleWorkflowClick(workflow: Workflow): void {
		goto(`/workflows/${workflow.workflowId}`);
	}

	async function handleCancelAll(): Promise<void> {
		const targets = workflows.filter(
			(w) => w.status === 'RUNNING' || w.status === 'PENDING' || w.status === 'ENQUEUED'
		);
		if (targets.length === 0) return;
		if (!confirm(`Cancel ${targets.length} active workflow(s) in this queue?`)) return;
		actionError = null;
		let done = 0;
		let errors = 0;
		for (const w of targets) {
			actionProgress = `Cancelling ${++done}/${targets.length}`;
			try { await workflowService.cancel(w.workflowId); } catch { errors++; }
		}
		actionProgress = null;
		if (errors > 0) actionError = `${errors} workflow(s) failed to cancel`;
		if (queueName) await fetchData(queueName);
	}

	async function handleResumeAll(): Promise<void> {
		const targets = workflows.filter(
			(w) => w.status === 'ERROR' || w.status === 'CANCELLED'
		);
		if (targets.length === 0) return;
		if (!confirm(`Resume ${targets.length} failed/cancelled workflow(s)?`)) return;
		actionError = null;
		let done = 0;
		let errors = 0;
		for (const w of targets) {
			actionProgress = `Resuming ${++done}/${targets.length}`;
			try { await workflowService.resume(w.workflowId); } catch { errors++; }
		}
		actionProgress = null;
		if (errors > 0) actionError = `${errors} workflow(s) failed to resume`;
		if (queueName) await fetchData(queueName);
	}

	async function handleDrainQueue(): Promise<void> {
		const targets = workflows.filter(
			(w) => w.status === 'PENDING' || w.status === 'ENQUEUED'
		);
		if (targets.length === 0) return;
		if (!confirm(`Drain queue: cancel ${targets.length} pending/enqueued workflow(s)?`)) return;
		actionError = null;
		let done = 0;
		let errors = 0;
		for (const w of targets) {
			actionProgress = `Draining ${++done}/${targets.length}`;
			try { await workflowService.cancel(w.workflowId); } catch { errors++; }
		}
		actionProgress = null;
		if (errors > 0) actionError = `${errors} workflow(s) failed to drain`;
		if (queueName) await fetchData(queueName);
	}
</script>

<svelte:head>
	<title>{queueName} - Queue - DuraDX Console</title>
</svelte:head>

<div class="space-y-6">
	<nav class="flex items-center gap-2 text-sm text-gray-500 dark:text-gray-400">
		<a href="/queues" class="hover:text-gray-700 dark:hover:text-gray-300">Queues</a>
		<span>/</span>
		<span class="font-medium text-gray-900 dark:text-white">{queueName}</span>
	</nav>

	{#if loading}
		<Skeleton variant="rectangular" height="160px" />
		<Skeleton variant="rectangular" height="400px" />
	{:else if error}
		<Card>
			<div class="py-12 text-center">
				<p class="text-red-500 dark:text-red-400">{error}</p>
				<a href="/queues" class="mt-4 inline-block text-violet-600 hover:underline dark:text-violet-400">Back to queues</a>
			</div>
		</Card>
	{:else if queue}
		<!-- Queue header -->
		<Card>
			<div class="flex items-start justify-between gap-4">
				<div class="min-w-0 flex-1">
					<div class="flex flex-wrap items-center gap-3">
						<h1 class="text-2xl font-bold text-gray-900 dark:text-white">{queue.name}</h1>
						{#if queue.isInternal}
							<Badge variant="warning" size="sm">Internal</Badge>
						{/if}
						{#if activeCount > 0}
							<span class="flex items-center gap-1.5 text-xs text-green-600 dark:text-green-400">
								<span class="h-1.5 w-1.5 animate-pulse rounded-full bg-green-500"></span>
								{activeCount} active
							</span>
						{/if}
					</div>
					<p class="mt-1 text-sm text-gray-500 dark:text-gray-400">
						{counts['all']} workflow{counts['all'] !== 1 ? 's' : ''} recorded
					</p>
				</div>
				<div class="flex shrink-0 items-center gap-2">
					{#if (counts['ERROR'] ?? 0) + (counts['CANCELLED'] ?? 0) > 0}
						<button
							type="button"
							class="rounded-md border border-violet-300 px-3 py-1.5 text-xs font-medium text-violet-700 hover:bg-violet-50 disabled:opacity-40 dark:border-violet-700 dark:text-violet-400 dark:hover:bg-violet-900/20"
							onclick={handleResumeAll}
							disabled={actionProgress !== null}
						>
							Resume Failed ({(counts['ERROR'] ?? 0) + (counts['CANCELLED'] ?? 0)})
						</button>
					{/if}
					{#if activeCount > 0}
						<button
							type="button"
							class="rounded-md border border-red-300 px-3 py-1.5 text-xs font-medium text-red-700 hover:bg-red-50 disabled:opacity-40 dark:border-red-700 dark:text-red-400 dark:hover:bg-red-900/20"
							onclick={handleCancelAll}
							disabled={actionProgress !== null}
						>
							Cancel All ({activeCount})
						</button>
					{/if}
					{#if (counts['PENDING'] ?? 0) + (counts['ENQUEUED'] ?? 0) > 0}
						<button
							type="button"
							class="rounded-md border border-orange-300 px-3 py-1.5 text-xs font-medium text-orange-700 hover:bg-orange-50 disabled:opacity-40 dark:border-orange-700 dark:text-orange-400 dark:hover:bg-orange-900/20"
							onclick={handleDrainQueue}
							disabled={actionProgress !== null}
						>
							Drain ({(counts['PENDING'] ?? 0) + (counts['ENQUEUED'] ?? 0)})
						</button>
					{/if}
					<button
						type="button"
						class="rounded-md border border-gray-200 p-2 text-gray-400 transition-colors hover:bg-gray-50 hover:text-gray-600 dark:border-gray-700 dark:hover:bg-gray-800 dark:hover:text-gray-300"
						onclick={() => fetchData(queueName)}
						title="Refresh"
					>
						<svg class="h-4 w-4" xmlns="http://www.w3.org/2000/svg" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2">
							<path stroke-linecap="round" stroke-linejoin="round" d="M4 4v5h.582m15.356 2A8.001 8.001 0 004.582 9m0 0H9m11 11v-5h-.581m0 0a8.003 8.003 0 01-15.357-2m15.357 2H15" />
						</svg>
					</button>
				</div>
			</div>
			{#if actionProgress}
				<div class="mt-3 text-xs text-violet-600 dark:text-violet-400">{actionProgress}</div>
			{/if}
			{#if actionError}
				<div class="mt-3 text-xs text-red-600 dark:text-red-400">{actionError}</div>
			{/if}

			<!-- Stats row -->
			<div class="mt-5 grid grid-cols-2 gap-3 sm:grid-cols-3 lg:grid-cols-6">
				<div class="rounded-lg bg-gray-50 p-3 dark:bg-gray-800/50">
					<p class="text-xs text-gray-500 dark:text-gray-400">Worker Concurrency</p>
					<p class="mt-1 text-xl font-bold text-gray-900 dark:text-white">{queue.workerConcurrency}</p>
				</div>
				<div class="rounded-lg bg-gray-50 p-3 dark:bg-gray-800/50">
					<p class="text-xs text-gray-500 dark:text-gray-400">Global Concurrency</p>
					<p class="mt-1 text-xl font-bold text-gray-900 dark:text-white">{queue.globalConcurrency ?? '∞'}</p>
				</div>
				<div class="rounded-lg bg-gray-50 p-3 dark:bg-gray-800/50">
					<p class="text-xs text-gray-500 dark:text-gray-400">Priority</p>
					<p class="mt-1 text-xl font-bold text-gray-900 dark:text-white">{queue.priorityEnabled ? 'On' : 'Off'}</p>
				</div>
				<div class="rounded-lg bg-cyan-50 p-3 dark:bg-cyan-900/20">
					<p class="text-xs text-cyan-600 dark:text-cyan-400">Running</p>
					<p class="mt-1 text-xl font-bold text-cyan-700 dark:text-cyan-300">{counts['RUNNING'] ?? 0}</p>
				</div>
				<div class="rounded-lg bg-yellow-50 p-3 dark:bg-yellow-900/20">
					<p class="text-xs text-yellow-600 dark:text-yellow-400">Pending</p>
					<p class="mt-1 text-xl font-bold text-yellow-700 dark:text-yellow-300">
						{(counts['PENDING'] ?? 0) + (counts['ENQUEUED'] ?? 0)}
					</p>
				</div>
				<div class="rounded-lg bg-red-50 p-3 dark:bg-red-900/20">
					<p class="text-xs text-red-600 dark:text-red-400">Failed</p>
					<p class="mt-1 text-xl font-bold text-red-700 dark:text-red-300">{counts['ERROR'] ?? 0}</p>
				</div>
			</div>
		</Card>

		<!-- Workflows card -->
		<Card>
			{#snippet header()}
				<div class="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
					<h2 class="text-lg font-semibold text-gray-900 dark:text-white">Workflows</h2>
					<!-- Status filter tabs -->
					<div class="flex flex-wrap gap-1">
						{#each statusTabs as tab}
							{@const tabCount = counts[tab.id] ?? 0}
							{#if tab.id === 'all' || tabCount > 0}
								<button
									type="button"
									class="inline-flex items-center gap-1.5 rounded-md px-2.5 py-1 text-xs font-medium transition-colors {activeTab === tab.id
										? 'bg-gray-900 text-white dark:bg-gray-100 dark:text-gray-900'
										: 'text-gray-600 hover:bg-gray-100 dark:text-gray-400 dark:hover:bg-gray-700'}"
									onclick={() => (activeTab = tab.id)}
								>
									{tab.label}
									<span class="rounded-full px-1.5 py-0.5 text-[10px] {activeTab === tab.id
										? 'bg-white/20 text-white dark:bg-black/20'
										: 'bg-gray-100 text-gray-600 dark:bg-gray-700 dark:text-gray-400'}">
										{tabCount}
									</span>
								</button>
							{/if}
						{/each}
					</div>
				</div>
			{/snippet}

			{#if filteredWorkflows.length === 0 && counts['all'] === 0}
				<!-- Truly empty queue -->
				<div class="py-12 text-center">
					<svg class="mx-auto h-12 w-12 text-gray-300 dark:text-gray-600" xmlns="http://www.w3.org/2000/svg" fill="none" viewBox="0 0 24 24" stroke="currentColor">
						<path stroke-linecap="round" stroke-linejoin="round" stroke-width="1.5" d="M19 11H5m14 0a2 2 0 012 2v6a2 2 0 01-2 2H5a2 2 0 01-2-2v-6a2 2 0 012-2m14 0V9a2 2 0 00-2-2M5 11V9a2 2 0 012-2m0 0V5a2 2 0 012-2h6a2 2 0 012 2v2M7 7h10" />
					</svg>
					<h3 class="mt-3 text-sm font-medium text-gray-900 dark:text-white">No workflows yet</h3>
					<p class="mt-1 text-sm text-gray-500 dark:text-gray-400">
						Workflows enqueued to <span class="font-mono font-medium">{queueName}</span> will appear here.
					</p>
				</div>
			{:else}
				<WorkflowTable
					workflows={filteredWorkflows}
					loading={false}
					compact
					onrowclick={handleWorkflowClick}
				/>
			{/if}
		</Card>
	{:else}
		<Card>
			<div class="py-12 text-center">
				<p class="text-gray-500 dark:text-gray-400">Queue "{queueName}" not found</p>
				<a href="/queues" class="mt-4 inline-block text-violet-600 hover:underline dark:text-violet-400">Back to queues</a>
			</div>
		</Card>
	{/if}
</div>
