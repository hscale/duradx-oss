<script lang="ts">
	import { goto } from '$app/navigation';
	import { browser } from '$app/environment';
	import QueueTable from '$components/queue/QueueTable.svelte';
	import QueueCard from '$components/queue/QueueCard.svelte';
	import { queueService } from '$services/queue';
	import type { Queue } from '$types/queue';

	let queues = $state<Queue[]>([]);
	let loading = $state(true);
	let error = $state<string | null>(null);
	let searchQuery = $state('');
	let viewMode = $state<'table' | 'cards'>('table');

	async function fetchQueues(): Promise<void> {
		loading = true;
		error = null;
		try {
			queues = await queueService.listUser();
		} catch (e) {
			error = e instanceof Error ? e.message : 'Unable to connect to server';
			queues = [];
		} finally {
			loading = false;
		}
	}

	let pollTimer: ReturnType<typeof setInterval> | null = null;

	$effect(() => {
		if (!browser) return;
		fetchQueues();

		// Auto-refresh every 15s
		pollTimer = setInterval(() => {
			fetchQueues();
		}, 15000);

		return () => {
			if (pollTimer) clearInterval(pollTimer);
		};
	});

	const filteredQueues = $derived(
		queues.filter((q) => q.name.toLowerCase().includes(searchQuery.toLowerCase()))
	);

	function handleQueueClick(queue: Queue): void {
		goto(`/queues/${queue.name}`);
	}
</script>

<svelte:head>
	<title>Queues - DuraDX Console</title>
</svelte:head>

<div class="space-y-6">
	<div class="flex flex-col gap-4 sm:flex-row sm:items-center sm:justify-between">
		<div>
			<h1 class="text-2xl font-bold text-gray-900 dark:text-white">Workflow Queues</h1>
			<p class="mt-1 text-sm text-gray-500 dark:text-gray-400">
				{filteredQueues.length} queue{filteredQueues.length !== 1 ? 's' : ''} registered
			</p>
		</div>

		<div class="flex items-center gap-3">
			<input
				type="search"
				placeholder="Search queues..."
				class="w-64 rounded-md border border-gray-300 bg-white px-3 py-2 text-sm placeholder-gray-400 focus:border-violet-500 focus:outline-none focus:ring-1 focus:ring-violet-500 dark:border-gray-600 dark:bg-gray-800 dark:text-white dark:placeholder-gray-500"
				bind:value={searchQuery}
			/>

			<button
				type="button"
				class="rounded-md border border-gray-300 p-2 text-gray-500 hover:bg-gray-50 hover:text-gray-700 dark:border-gray-600 dark:text-gray-400 dark:hover:bg-gray-700 dark:hover:text-gray-300"
				onclick={fetchQueues}
				disabled={loading}
				title="Refresh"
			>
				<svg class="h-5 w-5 {loading ? 'animate-spin' : ''}" xmlns="http://www.w3.org/2000/svg" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2">
					<path stroke-linecap="round" stroke-linejoin="round" d="M4 4v5h.582m15.356 2A8.001 8.001 0 004.582 9m0 0H9m11 11v-5h-.581m0 0a8.003 8.003 0 01-15.357-2m15.357 2H15" />
				</svg>
			</button>

			<div class="flex rounded-lg border border-gray-200 dark:border-gray-700">
				<button
					type="button"
					class="rounded-l-lg px-3 py-2 text-sm {viewMode === 'table' ? 'bg-violet-50 text-violet-600 dark:bg-violet-900/30 dark:text-violet-400' : 'text-gray-500 hover:bg-gray-50 dark:text-gray-400 dark:hover:bg-gray-700'}"
					onclick={() => (viewMode = 'table')}
				>
					<svg class="h-5 w-5" xmlns="http://www.w3.org/2000/svg" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2"><path stroke-linecap="round" stroke-linejoin="round" d="M4 6h16M4 10h16M4 14h16M4 18h16" /></svg>
				</button>
				<button
					type="button"
					class="rounded-r-lg px-3 py-2 text-sm {viewMode === 'cards' ? 'bg-violet-50 text-violet-600 dark:bg-violet-900/30 dark:text-violet-400' : 'text-gray-500 hover:bg-gray-50 dark:text-gray-400 dark:hover:bg-gray-700'}"
					onclick={() => (viewMode = 'cards')}
				>
					<svg class="h-5 w-5" xmlns="http://www.w3.org/2000/svg" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2"><path stroke-linecap="round" stroke-linejoin="round" d="M4 6a2 2 0 012-2h2a2 2 0 012 2v2a2 2 0 01-2 2H6a2 2 0 01-2-2V6zm10 0a2 2 0 012-2h2a2 2 0 012 2v2a2 2 0 01-2 2h-2a2 2 0 01-2-2V6zM4 16a2 2 0 012-2h2a2 2 0 012 2v2a2 2 0 01-2 2H6a2 2 0 01-2-2v-2zm10 0a2 2 0 012-2h2a2 2 0 012 2v2a2 2 0 01-2 2h-2a2 2 0 01-2-2v-2z" /></svg>
				</button>
			</div>
		</div>
	</div>

	{#if error}
		<div class="rounded-md border border-red-200 bg-red-50 px-4 py-3 text-sm text-red-700 dark:border-red-800 dark:bg-red-900/20 dark:text-red-400">
			{error}
		</div>
	{/if}

	{#if viewMode === 'table'}
		<QueueTable queues={filteredQueues} {loading} onrowclick={handleQueueClick} />
	{:else}
		<div class="grid gap-4 sm:grid-cols-2 lg:grid-cols-3">
			{#if loading}
				{#each Array(6) as _}
					<div class="h-40 animate-pulse rounded-lg bg-gray-200 dark:bg-gray-700"></div>
				{/each}
			{:else if filteredQueues.length === 0}
				<div class="col-span-full py-12 text-center">
					<svg class="mx-auto h-12 w-12 text-gray-400" xmlns="http://www.w3.org/2000/svg" fill="none" viewBox="0 0 24 24" stroke="currentColor"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="1.5" d="M19 11H5m14 0a2 2 0 012 2v6a2 2 0 01-2 2H5a2 2 0 01-2-2v-6a2 2 0 012-2m14 0V9a2 2 0 00-2-2M5 11V9a2 2 0 012-2m0 0V5a2 2 0 012-2h6a2 2 0 012 2v2M7 7h10" /></svg>
					<h3 class="mt-2 text-sm font-medium text-gray-900 dark:text-white">No queues found</h3>
					<p class="mt-1 text-sm text-gray-500 dark:text-gray-400">
						{searchQuery ? 'Try a different search term.' : 'No workflow queues have been registered yet.'}
					</p>
				</div>
			{:else}
				{#each filteredQueues as queue (queue.name)}
					<QueueCard {queue} onclick={handleQueueClick} />
				{/each}
			{/if}
		</div>
	{/if}
</div>
