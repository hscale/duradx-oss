<script lang="ts">
	import JsonViewer from '$holocene/JsonViewer.svelte';
	import type { Step } from '$types/workflow';
	import type { Workflow } from '$types/workflow';

	interface Props {
		workflow: Workflow;
		steps: Step[];
		class?: string;
	}

	const { workflow, steps, class: className = '' }: Props = $props();

	let expandedId = $state<number | null>(null);

	// Build timeline events: workflow start + all steps + workflow end
	interface TimelineEvent {
		id: string;
		label: string;
		kind: 'workflow-start' | 'step' | 'workflow-end';
		startMs: number;
		endMs: number | null;
		step?: Step;
		isSuccess: boolean;
		isFailed: boolean;
		isPending: boolean;
		isRetrying: boolean;
	}

	const events = $derived.by((): TimelineEvent[] => {
		const workflowStartMs = workflow.createdAt.getTime();
		const workflowEndMs = !workflow.isRunning ? workflow.updatedAt.getTime() : null;
		const nowMs = Date.now();

		const result: TimelineEvent[] = [];

		// Workflow start marker
		result.push({
			id: 'wf-start',
			label: workflow.workflowName,
			kind: 'workflow-start',
			startMs: workflowStartMs,
			endMs: workflowStartMs,
			isSuccess: false,
			isFailed: false,
			isPending: false,
			isRetrying: false
		});

		// Steps
		for (const step of steps) {
			const startMs = step.startedAt?.getTime() ?? workflowStartMs;
			const endMs = step.completedAt?.getTime() ?? (step.isPending ? null : nowMs);
			result.push({
				id: `step-${step.id}`,
				label: step.name,
				kind: 'step',
				startMs,
				endMs,
				step,
				isSuccess: step.isSuccess,
				isFailed: step.isFailed,
				isPending: step.isPending,
				isRetrying: step.isRetrying
			});
		}

		// Workflow end marker
		if (workflowEndMs) {
			result.push({
				id: 'wf-end',
				label: workflow.status,
				kind: 'workflow-end',
				startMs: workflowEndMs,
				endMs: workflowEndMs,
				isSuccess: workflow.status === 'SUCCESS',
				isFailed: workflow.status === 'ERROR',
				isPending: false,
				isRetrying: false
			});
		}

		return result;
	});

	// Time range for the axis
	const timeRange = $derived.by(() => {
		if (events.length === 0) return { minMs: Date.now(), maxMs: Date.now() + 1000 };
		const allMs = events.flatMap((e) => [e.startMs, e.endMs ?? e.startMs]);
		const minMs = Math.min(...allMs);
		const rawMax = Math.max(...allMs);
		const padding = Math.max((rawMax - minMs) * 0.05, 100);
		return { minMs, maxMs: rawMax + padding };
	});

	function pct(ms: number): number {
		const range = timeRange.maxMs - timeRange.minMs;
		if (range === 0) return 0;
		return ((ms - timeRange.minMs) / range) * 100;
	}

	function barWidth(event: TimelineEvent): number {
		const endMs = event.endMs ?? Date.now();
		const w = pct(endMs) - pct(event.startMs);
		return Math.max(w, 0.3);
	}

	function getBarClass(event: TimelineEvent): string {
		if (event.kind === 'workflow-start') return 'bg-violet-400 dark:bg-violet-500';
		if (event.kind === 'workflow-end') {
			if (event.isSuccess) return 'bg-green-500 dark:bg-green-600';
			if (event.isFailed) return 'bg-red-500 dark:bg-red-600';
			return 'bg-orange-400 dark:bg-orange-500';
		}
		if (event.isFailed) return 'bg-red-500 dark:bg-red-600';
		if (event.isRetrying) return 'bg-yellow-400 dark:bg-yellow-500 opacity-80';
		if (event.isPending) return 'bg-gray-300 dark:bg-gray-600';
		if (event.isSuccess) return 'bg-green-500 dark:bg-green-600';
		return 'bg-violet-400 dark:bg-violet-500 animate-pulse';
	}

	function formatDuration(ms: number): string {
		if (ms < 1000) return `${ms}ms`;
		if (ms < 60000) return `${(ms / 1000).toFixed(1)}s`;
		const m = Math.floor(ms / 60000);
		const s = ((ms % 60000) / 1000).toFixed(0);
		return `${m}m ${s}s`;
	}

	function formatAxisLabel(ms: number): string {
		const elapsed = ms - timeRange.minMs;
		return '+' + formatDuration(elapsed);
	}

	// Axis ticks (5 evenly spaced)
	const axisTicks = $derived.by((): number[] => {
		const range = timeRange.maxMs - timeRange.minMs;
		const step = range / 4;
		return [0, 1, 2, 3, 4].map((i) => timeRange.minMs + i * step);
	});

	function handleBarClick(event: TimelineEvent): void {
		if (event.kind !== 'step' || !event.step) return;
		expandedId = expandedId === event.step.id ? null : event.step.id;
	}
</script>

<div class="overflow-x-auto {className}">
	<div class="min-w-[480px]">
		<!-- Time axis -->
		<div class="relative mb-2 ml-44 h-6 border-b border-gray-200 dark:border-gray-700">
			{#each axisTicks as tick}
				<div
					class="absolute bottom-0 flex flex-col items-center"
					style="left: {pct(tick)}%"
				>
					<span class="mb-1 text-[10px] text-gray-400 dark:text-gray-500">{formatAxisLabel(tick)}</span>
					<span class="h-2 w-px bg-gray-300 dark:bg-gray-600"></span>
				</div>
			{/each}
		</div>

		<!-- Event rows -->
		<div class="space-y-1">
			{#each events as event (event.id)}
				{@const step = event.step}
				{@const isExpanded = step && expandedId === step.id}
				<div>
					<div class="flex items-center gap-2">
						<!-- Label -->
						<div class="w-44 shrink-0 truncate pr-2 text-right">
							<span class="text-xs {event.kind === 'workflow-start' || event.kind === 'workflow-end'
								? 'font-medium text-gray-700 dark:text-gray-300'
								: 'text-gray-600 dark:text-gray-400'}">
								{event.label}
							</span>
						</div>

						<!-- Bar track -->
						<div class="relative h-6 flex-1 rounded bg-gray-100 dark:bg-gray-800">
							<button
								type="button"
								class="absolute h-full rounded {getBarClass(event)} {event.kind === 'step' ? 'cursor-pointer hover:brightness-110' : 'cursor-default'} transition-all"
								style="left: {pct(event.startMs)}%; width: {barWidth(event)}%"
								onclick={() => handleBarClick(event)}
								disabled={event.kind !== 'step'}
								title="{event.label}{event.endMs ? ' — ' + formatDuration(event.endMs - event.startMs) : ''}"
							></button>

							<!-- Duration label inside bar (if wide enough) -->
							{#if event.endMs && barWidth(event) > 8}
								<span
									class="pointer-events-none absolute top-1/2 -translate-y-1/2 px-1 text-[10px] font-medium text-white"
									style="left: calc({pct(event.startMs)}% + 4px)"
								>
									{formatDuration(event.endMs - event.startMs)}
								</span>
							{/if}
						</div>
					</div>

					<!-- Expanded step detail -->
					{#if isExpanded && step}
						<div class="ml-44 mt-1 rounded-lg border border-gray-100 bg-gray-50 p-4 dark:border-gray-700 dark:bg-gray-800/50">
							<div class="space-y-3">
								<div class="grid grid-cols-3 gap-4 text-xs">
									<div>
										<p class="text-gray-500 dark:text-gray-400">Started</p>
										<p class="mt-0.5 font-mono text-gray-900 dark:text-white">
											{step.startedAt?.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', second: '2-digit' }) ?? '-'}
										</p>
									</div>
									<div>
										<p class="text-gray-500 dark:text-gray-400">Completed</p>
										<p class="mt-0.5 font-mono text-gray-900 dark:text-white">
											{step.completedAt?.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', second: '2-digit' }) ?? '-'}
										</p>
									</div>
									<div>
										<p class="text-gray-500 dark:text-gray-400">Duration</p>
										<p class="mt-0.5 font-mono text-gray-900 dark:text-white">
											{step.duration !== null ? formatDuration(step.duration) : '-'}
										</p>
									</div>
								</div>

								{#if step.childWorkflowId}
									<div>
										<p class="mb-1 text-xs text-gray-500 dark:text-gray-400">Child Workflow</p>
										<a href="/workflows/{step.childWorkflowId}" class="text-xs text-violet-600 hover:underline dark:text-violet-400">
											{step.childWorkflowId}
										</a>
									</div>
								{/if}

								{#if step.error}
									<div>
										<p class="mb-1 text-xs font-medium text-red-600 dark:text-red-400">Error</p>
										<pre class="overflow-x-auto rounded bg-red-50 p-2 text-xs text-red-700 dark:bg-red-900/20 dark:text-red-300">{step.error}</pre>
									</div>
								{/if}

								{#if step.output !== null}
									<div>
										<p class="mb-1 text-xs text-gray-500 dark:text-gray-400">Output</p>
										<JsonViewer data={step.output} />
									</div>
								{/if}
							</div>
						</div>
					{/if}
				</div>
			{/each}
		</div>
	</div>
</div>
