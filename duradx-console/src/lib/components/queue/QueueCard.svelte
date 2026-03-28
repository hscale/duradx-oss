<script lang="ts">
	import Badge from '$holocene/Badge.svelte';
	import type { Queue } from '$types/queue';

	interface Props {
		queue: Queue;
		onclick?: (queue: Queue) => void;
	}

	const { queue, onclick }: Props = $props();

	function handleClick(): void {
		onclick?.(queue);
	}

	function handleKeydown(event: KeyboardEvent): void {
		if (event.key === 'Enter' || event.key === ' ') {
			event.preventDefault();
			handleClick();
		}
	}
</script>

<div
	class="cursor-pointer rounded-lg border border-gray-200 bg-white p-4 transition-all hover:border-violet-300 hover:shadow-md dark:border-gray-700 dark:bg-gray-800 dark:hover:border-violet-500"
	onclick={handleClick}
	onkeydown={handleKeydown}
	tabindex="0"
	role="button"
>
	<div class="flex items-start justify-between">
		<div>
			<h3 class="text-lg font-semibold text-gray-900 dark:text-white">{queue.name}</h3>
			<p class="mt-1 text-sm text-gray-500 dark:text-gray-400">
				Worker concurrency: {queue.workerConcurrency}
				{#if queue.globalConcurrency !== null}
					<span class="mx-2">•</span>
					Global: {queue.globalConcurrency}
				{/if}
			</p>
		</div>
		<Badge variant="default" size="sm">Idle</Badge>
	</div>

	<div class="mt-4 grid grid-cols-2 gap-4">
		<div class="rounded-lg bg-gray-50 p-3 dark:bg-gray-700/50">
			<p class="text-xs text-gray-500 dark:text-gray-400">Priority</p>
			<p class="mt-1 text-sm font-medium text-gray-900 dark:text-white">
				{queue.priorityEnabled ? 'Enabled' : 'Disabled'}
			</p>
		</div>
		<div class="rounded-lg bg-gray-50 p-3 dark:bg-gray-700/50">
			<p class="text-xs text-gray-500 dark:text-gray-400">Internal</p>
			<p class="mt-1 text-sm font-medium text-gray-900 dark:text-white">
				{queue.isInternal ? 'Yes' : 'No'}
			</p>
		</div>
	</div>
</div>
