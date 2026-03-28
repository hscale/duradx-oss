<script lang="ts">
	import { page } from '$app/state';
	import { browser } from '$app/environment';
	import { goto } from '$app/navigation';
	import { error as kitError } from '@sveltejs/kit';
	import WorkflowHeader from '$components/workflow/WorkflowHeader.svelte';
	import StepTimeline from '$components/workflow/StepTimeline.svelte';
	import TimelineView from '$components/workflow/TimelineView.svelte';
	import ForkModal from '$components/workflow/ForkModal.svelte';
	import WorkflowGraph from '$components/workflow/WorkflowGraph.svelte';
	import SendEventModal from '$components/workflow/SendEventModal.svelte';
	import Breadcrumb from '$components/common/Breadcrumb.svelte';
	import Timestamp from '$components/common/Timestamp.svelte';
	import JsonViewer from '$holocene/JsonViewer.svelte';
	import CodeBlock from '$holocene/CodeBlock.svelte';
	import Card from '$holocene/Card.svelte';
	import Badge from '$holocene/Badge.svelte';
	import Skeleton from '$holocene/Skeleton.svelte';
	import type { Workflow, Step } from '$types/workflow';
	import { workflowService } from '$services/workflow';
	import { stateService } from '$lib/services/state';
	import { eventService } from '$lib/services/events';
	import type { WorkflowStateResponse, WorkflowEvent } from '$lib/api/types';
	import { ApiError } from '$api/client';

	const workflowId = $derived(page.params.id);

	let workflow = $state<Workflow | null>(null);
	let steps = $state<Step[]>([]);
	let loading = $state(true);
	let error = $state<string | null>(null);
	let activeTab = $state<'compact' | 'timeline' | 'graph' | 'raw' | 'events' | 'streams'>('compact');
	let forkOpen = $state(false);
	let sendEventOpen = $state(false);
	let pollTimer: ReturnType<typeof setTimeout> | null = null;
	let wasRunning = $state(false);

	// v2: workflow state (progress + type)
	let workflowState = $state<WorkflowStateResponse | null>(null);

	// v2: events (lazy loaded)
	let events = $state<WorkflowEvent[]>([]);
	let eventsLoading = $state(false);
	let eventsLoaded = $state(false);
	let eventsError = $state<string | null>(null);

	// v2: streams (lazy loaded)
	let streamEntries = $state<{ key: string; values: unknown[] }[]>([]);
	let streamsLoading = $state(false);
	let streamsLoaded = $state(false);
	let streamsError = $state<string | null>(null);

	// v2: expandable event payloads
	let expandedEvents = $state<Set<number>>(new Set());

	function toggleEventPayload(id: number): void {
		const next = new Set(expandedEvents);
		if (next.has(id)) {
			next.delete(id);
		} else {
			next.add(id);
		}
		expandedEvents = next;
	}

	$effect(() => {
		if (!browser || !workflowId) return;
		loadWorkflow(workflowId);
		return () => {
			if (pollTimer) clearTimeout(pollTimer);
		};
	});

	// Lazy-load events when the Events tab is selected
	$effect(() => {
		if (activeTab === 'events' && !eventsLoaded && !eventsLoading && workflowId) {
			loadEvents(workflowId);
		}
	});

	// Lazy-load streams when the Streams tab is selected
	$effect(() => {
		if (activeTab === 'streams' && !streamsLoaded && !streamsLoading && workflowId) {
			loadStreams(workflowId);
		}
	});

	async function loadEvents(id: string): Promise<void> {
		eventsLoading = true;
		eventsError = null;
		try {
			events = await eventService.list(id);
			eventsLoaded = true;
		} catch (err) {
			eventsError = err instanceof Error ? err.message : 'Failed to load events';
		} finally {
			eventsLoading = false;
		}
	}

	async function loadStreams(id: string): Promise<void> {
		streamsLoading = true;
		streamsError = null;
		try {
			const keysToTry: string[] = [`${id}:output`];
			// Also try step-specific stream keys
			if (steps.length > 0) {
				for (const step of steps) {
					if (step.stepIdText) {
						keysToTry.push(`${id}:${step.stepIdText}:output`);
					}
				}
			}
			const results: { key: string; values: unknown[] }[] = [];
			const settled = await Promise.allSettled(
				keysToTry.map(async (key) => {
					const values = await workflowService.getStepStream(id, key);
					return { key, values };
				})
			);
			for (const result of settled) {
				if (result.status === 'fulfilled' && Array.isArray(result.value.values) && result.value.values.length > 0) {
					results.push(result.value);
				}
			}
			streamEntries = results;
			streamsLoaded = true;
		} catch (err) {
			streamsError = err instanceof Error ? err.message : 'Failed to load streams';
		} finally {
			streamsLoading = false;
		}
	}

	async function loadWorkflow(id: string, silent = false): Promise<void> {
		if (!silent) {
			loading = true;
			// Reset stale state on navigation
			workflow = null;
			steps = [];
			workflowState = null;
			events = [];
			eventsLoaded = false;
			expandedEvents = new Set();
			streamEntries = [];
			streamsLoaded = false;
		}
		error = null;
		if (pollTimer) clearTimeout(pollTimer);
		try {
			const [wf, wfSteps, state] = await Promise.all([
				workflowService.get(id),
				workflowService.getSteps(id),
				stateService.get(id).catch(() => null),
			]);
			workflow = wf;
			steps = wfSteps;
			workflowState = state;

			// Refresh streams/events on silent poll if their tab is active
			if (silent && activeTab === 'streams') { streamsLoaded = false; }
			if (silent && activeTab === 'events') { eventsLoaded = false; }

			// Poll every 3s while running, plus one final poll after completion
			if (wf.isRunning) {
				wasRunning = true;
				pollTimer = setTimeout(() => loadWorkflow(id, true), 3000);
			} else if (wasRunning) {
				// Workflow just completed — do one final refresh to capture terminal state
				wasRunning = false;
				pollTimer = setTimeout(() => loadWorkflow(id, true), 1000);
			}
		} catch (err) {
			if (err instanceof ApiError && err.status === 404) {
				throw kitError(404, `Workflow not found: ${id}`);
			}
			error = err instanceof Error ? err.message : 'Failed to load workflow';
		} finally {
			if (!silent) loading = false;
		}
	}

	// Progress bar color based on status
	const progressBarColor = $derived.by(() => {
		if (!workflowState) return 'bg-blue-500';
		const s = workflowState.status.toUpperCase();
		if (s === 'SUCCESS') return 'bg-green-500';
		if (s === 'ERROR') return 'bg-red-500';
		return 'bg-blue-500';
	});

	// Whether to show the progress section
	const showProgress = $derived(
		workflowState !== null &&
		(workflow?.isRunning || workflowState.workflow_type === 'dag')
	);

	// Event type badge variant
	function eventBadgeVariant(eventType: string): 'default' | 'primary' | 'success' | 'warning' | 'error' | 'info' {
		const t = eventType.toLowerCase();
		if (t.includes('error') || t.includes('fail')) return 'error';
		if (t.includes('success') || t.includes('complete')) return 'success';
		if (t.includes('start') || t.includes('run')) return 'info';
		if (t.includes('cancel') || t.includes('timeout')) return 'warning';
		return 'default';
	}

	const canCancel = $derived(
		workflow?.status === 'RUNNING' ||
		workflow?.status === 'PENDING' ||
		workflow?.status === 'ENQUEUED'
	);
	const canResume = $derived(
		workflow?.status === 'CANCELLED' ||
		workflow?.status === 'ERROR'
	);
	const canRetry = $derived(workflow?.status === 'ERROR');

	async function handleCancel(): Promise<void> {
		if (!workflow) return;
		if (!confirm('Cancel this workflow?')) return;
		try {
			await workflowService.cancel(workflow.workflowId);
			await loadWorkflow(workflowId);
		} catch (err) {
			error = err instanceof Error ? err.message : 'Failed to cancel workflow';
		}
	}

	async function handleResume(): Promise<void> {
		if (!workflow) return;
		if (!confirm('Resume this workflow?')) return;
		try {
			await workflowService.resume(workflow.workflowId);
			await loadWorkflow(workflowId);
		} catch (err) {
			error = err instanceof Error ? err.message : 'Failed to resume workflow';
		}
	}

	async function handleRetry(): Promise<void> {
		forkOpen = true;
	}

	function handleForkSuccess(newId: string): void {
		forkOpen = false;
		goto(`/workflows/${newId}`);
	}

	function handleSendEventSuccess(): void {
		sendEventOpen = false;
		loadWorkflow(workflowId, true);
	}

	const breadcrumbItems = $derived([
		{ label: 'Workflows', href: '/workflows' },
		...(workflow?.workflowName
			? [{ label: workflow.workflowName, href: `/workflows?workflowName=${encodeURIComponent(workflow.workflowName)}` }]
			: []),
		{ label: workflowId.slice(0, 8) + '\u2026' }
	]);
</script>

<svelte:head>
	<title>{workflow?.workflowName ?? workflowId} - DuraDX Console</title>
</svelte:head>

<div class="space-y-6">
	<!-- Breadcrumb -->
	<Breadcrumb items={breadcrumbItems} />

	<!-- ForkModal -->
	<ForkModal
		{workflowId}
		{steps}
		open={forkOpen}
		onclose={() => (forkOpen = false)}
		onsuccess={handleForkSuccess}
	/>

	<!-- SendEventModal -->
	<SendEventModal
		{workflowId}
		open={sendEventOpen}
		onclose={() => (sendEventOpen = false)}
		onsuccess={handleSendEventSuccess}
	/>

	{#if error}
		<div class="rounded-md border border-red-200 bg-red-50 px-4 py-3 text-sm text-red-700 dark:border-red-800 dark:bg-red-900/20 dark:text-red-400">
			{error}
		</div>
	{/if}

	{#if loading}
		<Skeleton variant="rectangular" height="200px" />
		<div class="grid gap-6 lg:grid-cols-3">
			<div class="lg:col-span-2"><Skeleton variant="rectangular" height="400px" /></div>
			<div><Skeleton variant="rectangular" height="400px" /></div>
		</div>
	{:else if workflow}
		<WorkflowHeader
			workflowId={workflow.workflowId}
			workflowName={workflow.workflowName}
			status={workflow.status}
			createdAt={workflow.createdAt}
			updatedAt={workflow.updatedAt}
			startedAt={workflow.startedAt}
			{canCancel}
			{canRetry}
			{canResume}
			canSend={workflow.status === 'RUNNING' || workflow.status === 'PENDING'}
			oncancel={handleCancel}
			onretry={handleRetry}
			onresume={handleResume}
			onsend={() => (sendEventOpen = true)}
		/>

		<!-- Progress bar (v2) -->
		{#if showProgress && workflowState}
			<div class="rounded-lg border border-gray-200 bg-white p-4 dark:border-gray-700 dark:bg-gray-900">
				<div class="flex items-center justify-between mb-2">
					<div class="flex items-center gap-3">
						<span class="text-sm font-medium text-gray-700 dark:text-gray-300">
							{workflowState.progress.completed}/{workflowState.progress.total_steps} steps completed ({workflowState.progress.percentage}%)
						</span>
						<Badge variant={workflowState.workflow_type === 'dag' ? 'primary' : 'default'} size="sm" rounded>
							{workflowState.workflow_type}
						</Badge>
					</div>
					{#if workflowState.progress.running > 0}
						<span class="text-xs text-gray-500 dark:text-gray-400">
							{workflowState.progress.running} running, {workflowState.progress.pending} pending
						</span>
					{/if}
				</div>
				<div class="h-1.5 w-full rounded-full bg-gray-200 dark:bg-gray-700">
					<div
						class="h-1.5 rounded-full transition-all duration-500 {progressBarColor}"
						style="width: {workflowState.progress.percentage}%"
					></div>
				</div>
			</div>
		{/if}

		<div class="grid gap-6 lg:grid-cols-3">
			<!-- Main content -->
			<div class="space-y-6 lg:col-span-2">

				<!-- Steps card with tabs -->
				<Card>
					{#snippet header()}
						<div class="flex items-center justify-between">
							<div class="flex items-center gap-4">
								<h2 class="text-lg font-semibold text-gray-900 dark:text-white">
									Steps
									{#if steps.length > 0}
										<span class="ml-1 text-sm font-normal text-gray-500 dark:text-gray-400">({steps.length})</span>
									{/if}
								</h2>
								<!-- View tabs -->
								<div class="flex rounded-md border border-gray-200 dark:border-gray-700">
									<button
										type="button"
										class="rounded-l-md px-3 py-1 text-xs font-medium transition-colors {activeTab === 'compact'
											? 'bg-gray-900 text-white dark:bg-gray-100 dark:text-gray-900'
											: 'text-gray-600 hover:bg-gray-50 dark:text-gray-400 dark:hover:bg-gray-800'}"
										onclick={() => (activeTab = 'compact')}
									>
										Compact
									</button>
									<button
										type="button"
										class="px-3 py-1 text-xs font-medium transition-colors {activeTab === 'timeline'
											? 'bg-gray-900 text-white dark:bg-gray-100 dark:text-gray-900'
											: 'text-gray-600 hover:bg-gray-50 dark:text-gray-400 dark:hover:bg-gray-800'}"
										onclick={() => (activeTab = 'timeline')}
									>
										Timeline
									</button>
									<button
										type="button"
										class="px-3 py-1 text-xs font-medium transition-colors {activeTab === 'graph'
											? 'bg-gray-900 text-white dark:bg-gray-100 dark:text-gray-900'
											: 'text-gray-600 hover:bg-gray-50 dark:text-gray-400 dark:hover:bg-gray-800'}"
										onclick={() => (activeTab = 'graph')}
									>
										Graph
									</button>
									<button
										type="button"
										class="px-3 py-1 text-xs font-medium transition-colors {activeTab === 'raw'
											? 'bg-gray-900 text-white dark:bg-gray-100 dark:text-gray-900'
											: 'text-gray-600 hover:bg-gray-50 dark:text-gray-400 dark:hover:bg-gray-800'}"
										onclick={() => (activeTab = 'raw')}
									>
										Raw JSON
									</button>
									<button
										type="button"
										class="px-3 py-1 text-xs font-medium transition-colors {activeTab === 'events'
											? 'bg-gray-900 text-white dark:bg-gray-100 dark:text-gray-900'
											: 'text-gray-600 hover:bg-gray-50 dark:text-gray-400 dark:hover:bg-gray-800'}"
										onclick={() => (activeTab = 'events')}
									>
										Events
									</button>
									<button
										type="button"
										class="rounded-r-md px-3 py-1 text-xs font-medium transition-colors {activeTab === 'streams'
											? 'bg-gray-900 text-white dark:bg-gray-100 dark:text-gray-900'
											: 'text-gray-600 hover:bg-gray-50 dark:text-gray-400 dark:hover:bg-gray-800'}"
										onclick={() => (activeTab = 'streams')}
									>
										Streams
									</button>
								</div>
							</div>
							{#if workflow.isRunning}
								<span class="flex items-center gap-1.5 text-xs text-green-600 dark:text-green-400">
									<span class="h-1.5 w-1.5 animate-pulse rounded-full bg-green-500"></span>
									Live
								</span>
							{/if}
						</div>
					{/snippet}

					{#if activeTab === 'compact'}
						<StepTimeline {steps} />
					{:else if activeTab === 'timeline'}
						<TimelineView {workflow} {steps} />
					{:else if activeTab === 'graph'}
						<WorkflowGraph {workflow} {steps} dagNodes={workflowState?.dag_nodes ?? null} class="p-2" />
					{:else if activeTab === 'raw'}
						<CodeBlock content={workflow} language="json" maxHeight={600} />
					{:else if activeTab === 'events'}
						<!-- Events tab content -->
						{#if eventsLoading}
							<div class="space-y-3 p-4">
								<Skeleton variant="rectangular" height="40px" />
								<Skeleton variant="rectangular" height="40px" />
								<Skeleton variant="rectangular" height="40px" />
							</div>
						{:else if eventsError}
							<div class="rounded-md border border-red-200 bg-red-50 px-4 py-3 text-sm text-red-700 dark:border-red-800 dark:bg-red-900/20 dark:text-red-400">
								{eventsError}
							</div>
						{:else if events.length === 0}
							<div class="py-8 text-center text-sm text-gray-500 dark:text-gray-400">No events recorded</div>
						{:else}
							<div class="divide-y divide-gray-100 dark:divide-gray-800">
								{#each events as event (event.id)}
									<div class="px-2 py-3">
										<div class="flex items-center justify-between gap-3">
											<div class="flex items-center gap-3 min-w-0">
												<Timestamp date={event.created_at} format="relative" compact />
												<Badge variant={eventBadgeVariant(event.event_type)} size="sm" rounded>
													{event.event_type}
												</Badge>
												{#if event.node_id}
													<span class="truncate text-xs font-mono text-gray-500 dark:text-gray-400">
														{event.node_id}
													</span>
												{/if}
											</div>
											{#if event.payload}
												<button
													type="button"
													class="shrink-0 text-xs text-violet-600 hover:underline dark:text-violet-400"
													onclick={() => toggleEventPayload(event.id)}
												>
													{expandedEvents.has(event.id) ? 'Hide' : 'Payload'}
												</button>
											{/if}
										</div>
										{#if event.payload && expandedEvents.has(event.id)}
											<div class="mt-2 ml-1">
												<JsonViewer data={(() => { try { return JSON.parse(event.payload ?? ''); } catch { return event.payload; } })()} />
											</div>
										{/if}
									</div>
								{/each}
							</div>
						{/if}
					{:else if activeTab === 'streams'}
						<!-- Streams tab content -->
						{#if streamsLoading}
							<div class="space-y-3 p-4">
								<Skeleton variant="rectangular" height="40px" />
								<Skeleton variant="rectangular" height="40px" />
								<Skeleton variant="rectangular" height="40px" />
							</div>
						{:else if streamsError}
							<div class="rounded-md border border-red-200 bg-red-50 px-4 py-3 text-sm text-red-700 dark:border-red-800 dark:bg-red-900/20 dark:text-red-400">
								{streamsError}
							</div>
						{:else if streamEntries.length === 0}
							<div class="py-8 text-center text-sm text-gray-500 dark:text-gray-400">No streams available</div>
						{:else}
							<div class="divide-y divide-gray-100 dark:divide-gray-800">
								{#each streamEntries as stream}
									<div class="px-2 py-3">
										<h3 class="mb-2 text-xs font-semibold text-gray-700 dark:text-gray-300 font-mono">{stream.key}</h3>
										<div class="space-y-1">
											{#each stream.values as value, idx}
												<div class="flex items-start gap-2 text-sm">
													<span class="shrink-0 w-8 text-right text-xs text-gray-400 font-mono">{idx}</span>
													<div class="flex-1 text-xs"><JsonViewer data={value} /></div>
												</div>
											{/each}
										</div>
									</div>
								{/each}
							</div>
						{/if}
					{/if}
				</Card>

				<!-- Input -->
				{#if workflow.input}
					<Card>
						{#snippet header()}
							<h2 class="text-lg font-semibold text-gray-900 dark:text-white">Input</h2>
						{/snippet}
						<JsonViewer data={workflow.input} />
					</Card>
				{/if}

				<!-- Output -->
				{#if workflow.output}
					<Card>
						{#snippet header()}
							<h2 class="text-lg font-semibold text-gray-900 dark:text-white">Output</h2>
						{/snippet}
						<JsonViewer data={workflow.output} />
					</Card>
				{/if}

				<!-- Error -->
				{#if workflow.error}
					<Card>
						{#snippet header()}
							<h2 class="text-lg font-semibold text-red-600 dark:text-red-400">Error</h2>
						{/snippet}
						<div class="rounded-lg bg-red-50 p-4 dark:bg-red-900/20">
							<pre class="whitespace-pre-wrap text-sm text-red-700 dark:text-red-300">{workflow.error}</pre>
						</div>
					</Card>
				{/if}
			</div>

			<!-- Sidebar -->
			<div class="space-y-6">
				<Card>
					{#snippet header()}
						<h2 class="text-lg font-semibold text-gray-900 dark:text-white">Metadata</h2>
					{/snippet}
					<dl class="space-y-3 text-sm">
						<div>
							<dt class="text-gray-500 dark:text-gray-400">Queue</dt>
							<dd class="mt-0.5 font-medium text-gray-900 dark:text-white">
								{#if workflow.queueName}
									<a href="/queues/{workflow.queueName}" class="text-violet-600 hover:underline dark:text-violet-400">{workflow.queueName}</a>
								{:else}
									<span class="text-gray-400">-</span>
								{/if}
							</dd>
						</div>
						<div>
							<dt class="text-gray-500 dark:text-gray-400">Executor</dt>
							<dd class="mt-0.5 font-mono text-xs text-gray-900 dark:text-white">{workflow.executorId ?? '-'}</dd>
						</div>
						<div>
							<dt class="text-gray-500 dark:text-gray-400">App Version</dt>
							<dd class="mt-0.5 font-mono text-xs break-all text-gray-900 dark:text-white">
								{workflow.applicationVersion ? workflow.applicationVersion.slice(0, 20) + '...' : '-'}
							</dd>
						</div>
						<div>
							<dt class="text-gray-500 dark:text-gray-400">Priority</dt>
							<dd class="mt-0.5 text-gray-900 dark:text-white">{workflow.priority}</dd>
						</div>
						<div>
							<dt class="text-gray-500 dark:text-gray-400">Attempts</dt>
							<dd class="mt-0.5 text-gray-900 dark:text-white">{workflow.attempts}</dd>
						</div>
						{#if workflow.authenticatedUser}
							<div>
								<dt class="text-gray-500 dark:text-gray-400">User</dt>
								<dd class="mt-0.5 text-gray-900 dark:text-white">{workflow.authenticatedUser}</dd>
							</div>
						{/if}
						{#if workflow.deduplicationId}
							<div>
								<dt class="text-gray-500 dark:text-gray-400">Dedup ID</dt>
								<dd class="mt-0.5 font-mono text-xs break-all text-gray-900 dark:text-white">{workflow.deduplicationId}</dd>
							</div>
						{/if}
					</dl>
				</Card>
			</div>
		</div>
	{:else if !error}
		<Card>
			<div class="py-12 text-center">
				<p class="text-gray-500 dark:text-gray-400">Workflow not found</p>
				<a href="/workflows" class="mt-4 inline-block text-violet-600 hover:underline dark:text-violet-400">Back to workflows</a>
			</div>
		</Card>
	{/if}
</div>
