<script lang="ts">
	import Table from '$holocene/Table.svelte';
	import Badge from '$holocene/Badge.svelte';
	import type { Queue } from '$types/queue';

	interface Props {
		queues: Queue[];
		loading?: boolean;
		onrowclick?: (queue: Queue) => void;
	}

	const { queues, loading = false, onrowclick }: Props = $props();

	function handleRowClick(queue: Queue): void {
		onrowclick?.(queue);
	}
</script>

<Table hoverable bordered={false} isEmpty={!loading && queues.length === 0}>
	{#snippet header()}
		<tr>
			<th class="px-4 py-3 text-left text-xs font-medium uppercase tracking-wider text-gray-500 dark:text-gray-400">Name</th>
			<th class="px-4 py-3 text-left text-xs font-medium uppercase tracking-wider text-gray-500 dark:text-gray-400">Worker Concurrency</th>
			<th class="px-4 py-3 text-left text-xs font-medium uppercase tracking-wider text-gray-500 dark:text-gray-400">Global Concurrency</th>
			<th class="px-4 py-3 text-left text-xs font-medium uppercase tracking-wider text-gray-500 dark:text-gray-400">Priority</th>
			<th class="px-4 py-3 text-left text-xs font-medium uppercase tracking-wider text-gray-500 dark:text-gray-400">Status</th>
			<th class="px-4 py-3 text-right text-xs font-medium uppercase tracking-wider text-gray-500 dark:text-gray-400"></th>
		</tr>
	{/snippet}

	{#snippet children()}
		{#if loading}
			{#each Array(5) as _}
				<tr>
					{#each Array(6) as _}
						<td class="px-4 py-4">
							<div class="h-4 w-20 animate-pulse rounded bg-gray-200 dark:bg-gray-700"></div>
						</td>
					{/each}
				</tr>
			{/each}
		{:else}
			{#each queues as queue (queue.name)}
				<tr
					class="cursor-pointer transition-colors hover:bg-gray-50 dark:hover:bg-gray-700/50"
					onclick={() => handleRowClick(queue)}
					tabindex="0"
					role="button"
				>
					<td class="whitespace-nowrap px-4 py-4">
						<a
							href="/queues/{queue.name}"
							class="font-medium text-violet-600 hover:text-violet-700 hover:underline dark:text-violet-400"
							onclick={(e) => e.stopPropagation()}
						>
							{queue.name}
						</a>
					</td>
					<td class="whitespace-nowrap px-4 py-4 text-sm text-gray-900 dark:text-gray-100">
						{queue.workerConcurrency}
					</td>
					<td class="whitespace-nowrap px-4 py-4 text-sm text-gray-900 dark:text-gray-100">
						{#if queue.globalConcurrency !== null}
							{queue.globalConcurrency}
						{:else}
							<span class="text-gray-400 dark:text-gray-500">-</span>
						{/if}
					</td>
					<td class="whitespace-nowrap px-4 py-4 text-sm text-gray-900 dark:text-gray-100">
						{#if queue.priorityEnabled}
							<Badge variant="info" size="sm">Enabled</Badge>
						{:else}
							<span class="text-gray-400 dark:text-gray-500">-</span>
						{/if}
					</td>
					<td class="whitespace-nowrap px-4 py-4">
						{#if queue.runningCount > 0}
							<Badge variant="success" size="sm">{queue.runningCount} running</Badge>
						{:else if queue.pendingCount > 0}
							<Badge variant="warning" size="sm">{queue.pendingCount} pending</Badge>
						{:else}
							<Badge variant="default" size="sm">Idle</Badge>
						{/if}
					</td>
					<td class="whitespace-nowrap px-4 py-4 text-right">
						<a
							href="/queues/{queue.name}"
							class="inline-flex items-center gap-1 text-sm text-gray-500 hover:text-gray-700 dark:text-gray-400 dark:hover:text-gray-300"
							onclick={(e) => e.stopPropagation()}
						>
							<span class="hidden sm:inline">View</span>
							<svg class="h-4 w-4" xmlns="http://www.w3.org/2000/svg" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2">
								<path stroke-linecap="round" stroke-linejoin="round" d="M9 5l7 7-7 7" />
							</svg>
						</a>
					</td>
				</tr>
			{/each}
		{/if}
	{/snippet}

	{#snippet empty()}
		<div class="py-12 text-center">
			<svg class="mx-auto h-12 w-12 text-gray-400" xmlns="http://www.w3.org/2000/svg" fill="none" viewBox="0 0 24 24" stroke="currentColor">
				<path stroke-linecap="round" stroke-linejoin="round" stroke-width="1.5" d="M19 11H5m14 0a2 2 0 012 2v6a2 2 0 01-2 2H5a2 2 0 01-2-2v-6a2 2 0 012-2m14 0V9a2 2 0 00-2-2M5 11V9a2 2 0 012-2m0 0V5a2 2 0 012-2h6a2 2 0 012 2v2M7 7h10" />
			</svg>
			<h3 class="mt-2 text-sm font-medium text-gray-900 dark:text-white">No queues</h3>
			<p class="mt-1 text-sm text-gray-500 dark:text-gray-400">No workflow queues have been registered yet.</p>
		</div>
	{/snippet}
</Table>
