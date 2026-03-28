<script lang="ts">
	import JsonViewer from '$holocene/JsonViewer.svelte';
	import type { Step } from '$types/workflow';

	interface Props {
		steps: Step[];
		class?: string;
	}

	const { steps, class: className = '' }: Props = $props();

	// Track which steps are expanded
	let expanded = $state<Set<number>>(new Set());

	function toggleExpand(id: number): void {
		const next = new Set(expanded);
		if (next.has(id)) {
			next.delete(id);
		} else {
			next.add(id);
		}
		expanded = next;
	}

	function getConnectorClass(step: Step): string {
		if (step.isFailed) return 'border-red-300 dark:border-red-700';
		if (step.isRetrying) return 'border-yellow-300 dark:border-yellow-600 border-dashed animate-[dash_1s_linear_infinite]';
		if (step.isPending) return 'border-gray-300 dark:border-gray-600 border-dashed';
		return 'border-gray-200 dark:border-gray-700';
	}

	function getDotClass(step: Step): string {
		if (step.isFailed) return 'bg-red-500 ring-red-100 dark:ring-red-900/30';
		if (step.isRetrying) return 'bg-yellow-400 ring-yellow-100 dark:ring-yellow-900/30 animate-pulse';
		if (step.isPending) return 'bg-gray-300 dark:bg-gray-600 ring-gray-100 dark:ring-gray-700';
		if (step.isSuccess) return 'bg-green-500 ring-green-100 dark:ring-green-900/30';
		return 'bg-violet-500 ring-violet-100 dark:ring-violet-900/30 animate-pulse';
	}

	function getStatusIcon(step: Step): string {
		if (step.isFailed) return 'M6 18L18 6M6 6l12 12';
		if (step.isRetrying) return 'M4 4v5h.582m15.356 2A8.001 8.001 0 004.582 9m0 0H9m11 11v-5h-.581m0 0a8.003 8.003 0 01-15.357-2m15.357 2H15';
		if (step.isPending) return 'M12 8v4l3 3m6-3a9 9 0 11-18 0 9 9 0 0118 0z';
		if (step.isSuccess) return 'M5 13l4 4L19 7';
		return 'M4 4v5h.582m15.356 2A8.001 8.001 0 004.582 9m0 0H9m11 11v-5h-.581m0 0a8.003 8.003 0 01-15.357-2m15.357 2H15';
	}

	function getStatusLabel(step: Step): string {
		if (step.isFailed) return 'Failed';
		if (step.isRetrying) return 'Retrying';
		if (step.isPending) return 'Pending';
		if (step.isSuccess) return 'Success';
		return 'Running';
	}

	function formatDuration(ms: number | null): string {
		if (ms === null) return '';
		if (ms < 1000) return `${ms}ms`;
		if (ms < 60000) return `${(ms / 1000).toFixed(1)}s`;
		const m = Math.floor(ms / 60000);
		const s = ((ms % 60000) / 1000).toFixed(0);
		return `${m}m ${s}s`;
	}

	function formatTime(d: Date | null): string {
		if (!d) return '-';
		return d.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', second: '2-digit', fractionalSecondDigits: 3 });
	}
</script>

<style>
	@keyframes dash {
		to { stroke-dashoffset: -20; }
	}
</style>

<div class="relative {className}">
	{#if steps.length === 0}
		<div class="py-8 text-center text-sm text-gray-500 dark:text-gray-400">No steps recorded yet</div>
	{:else}
		{#each steps as step, i (step.id)}
			{@const isOpen = expanded.has(step.id)}
			<div class="relative {i !== steps.length - 1 ? 'pb-0' : ''}">
				<!-- Vertical connector line -->
				{#if i !== steps.length - 1}
					<span
						class="absolute left-4 top-8 h-full w-0 border-l-2 {getConnectorClass(step)}"
						aria-hidden="true"
					></span>
				{/if}

				<!-- Step row -->
				<button
					type="button"
					class="relative flex w-full items-start gap-3 rounded-lg px-2 py-3 text-left transition-colors hover:bg-gray-50 dark:hover:bg-gray-800/50"
					onclick={() => toggleExpand(step.id)}
					aria-expanded={isOpen}
				>
					<!-- Dot -->
					<span class="mt-0.5 flex h-8 w-8 shrink-0 items-center justify-center rounded-full ring-4 {getDotClass(step)}">
						<svg class="h-4 w-4 text-white" xmlns="http://www.w3.org/2000/svg" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2">
							<path stroke-linecap="round" stroke-linejoin="round" d={getStatusIcon(step)} />
						</svg>
					</span>

					<!-- Content -->
					<div class="min-w-0 flex-1">
						<div class="flex items-center justify-between gap-2">
							<div class="flex items-center gap-2 min-w-0">
								<span class="truncate text-sm font-medium text-gray-900 dark:text-white">{step.name}</span>
								<span class="shrink-0 text-xs text-gray-400 dark:text-gray-500">#{step.id}</span>
								{#if step.stepIdText}
									<span class="shrink-0 rounded bg-gray-100 px-1.5 py-0.5 text-xs font-mono text-gray-600 dark:bg-gray-700 dark:text-gray-300">Node: {step.stepIdText}</span>
								{/if}
							</div>
							<div class="flex shrink-0 items-center gap-3">
								{#if step.duration !== null}
									<span class="text-xs text-gray-500 dark:text-gray-400">{formatDuration(step.duration)}</span>
								{/if}
								<span class="text-xs font-medium {step.isFailed ? 'text-red-500' : step.isRetrying ? 'text-yellow-500' : step.isSuccess ? 'text-green-500' : 'text-gray-400'}">
									{getStatusLabel(step)}
								</span>
								<!-- Chevron -->
								<svg
									class="h-4 w-4 text-gray-400 transition-transform {isOpen ? 'rotate-180' : ''}"
									xmlns="http://www.w3.org/2000/svg" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2"
								>
									<path stroke-linecap="round" stroke-linejoin="round" d="M19 9l-7 7-7-7" />
								</svg>
							</div>
						</div>
					</div>
				</button>

				<!-- Expanded detail -->
				{#if isOpen}
					<div class="ml-11 mb-2 space-y-3 rounded-lg border border-gray-100 bg-gray-50 p-4 dark:border-gray-700 dark:bg-gray-800/50">
						<!-- Timing row -->
						<div class="grid grid-cols-2 gap-4 text-xs sm:grid-cols-3">
							<div>
								<p class="text-gray-500 dark:text-gray-400">Started</p>
								<p class="mt-0.5 font-mono text-gray-900 dark:text-white">{formatTime(step.startedAt)}</p>
							</div>
							<div>
								<p class="text-gray-500 dark:text-gray-400">Completed</p>
								<p class="mt-0.5 font-mono text-gray-900 dark:text-white">{formatTime(step.completedAt)}</p>
							</div>
							<div>
								<p class="text-gray-500 dark:text-gray-400">Duration</p>
								<p class="mt-0.5 font-mono text-gray-900 dark:text-white">{formatDuration(step.duration) || '-'}</p>
							</div>
						</div>

						<!-- Child workflow -->
						{#if step.childWorkflowId}
							<div>
								<p class="mb-1 text-xs text-gray-500 dark:text-gray-400">Child Workflow</p>
								<a
									href="/workflows/{step.childWorkflowId}"
									class="inline-flex items-center gap-1 text-xs text-violet-600 hover:underline dark:text-violet-400"
									onclick={(e) => e.stopPropagation()}
								>
									{step.childWorkflowId}
									<svg class="h-3 w-3" xmlns="http://www.w3.org/2000/svg" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2">
										<path stroke-linecap="round" stroke-linejoin="round" d="M10 6H6a2 2 0 00-2 2v10a2 2 0 002 2h10a2 2 0 002-2v-4M14 4h6m0 0v6m0-6L10 14" />
									</svg>
								</a>
							</div>
						{/if}

						<!-- Error -->
						{#if step.error}
							<div>
								<p class="mb-1 text-xs font-medium text-red-600 dark:text-red-400">Error</p>
								<pre class="overflow-x-auto rounded bg-red-50 p-2 text-xs text-red-700 dark:bg-red-900/20 dark:text-red-300">{step.error}</pre>
							</div>
						{/if}

						<!-- Output -->
						{#if step.output !== null}
							<div>
								<p class="mb-1 text-xs text-gray-500 dark:text-gray-400">Output</p>
								<JsonViewer data={step.output} />
							</div>
						{/if}
					</div>
				{/if}
			</div>
		{/each}
	{/if}
</div>
