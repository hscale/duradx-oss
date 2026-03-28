<script lang="ts">
	import { browser } from '$app/environment';
	import Card from '$holocene/Card.svelte';
	import Badge from '$holocene/Badge.svelte';
	import EmptyState from '$components/common/EmptyState.svelte';
	import Skeleton from '$holocene/Skeleton.svelte';
	import Timestamp from '$components/common/Timestamp.svelte';
	import Button from '$holocene/Button.svelte';
	import { scheduleService, type ScheduleInfo } from '$services/schedule';
	import { workflowService } from '$services/workflow';
	import type { Workflow } from '$types/workflow';
	import type { WorkflowStatus } from '$api/types';

	interface ScheduleRow extends ScheduleInfo {
		totalRuns: number;
		recentSuccess: number;
		recentError: number;
		lastStatus: WorkflowStatus | null;
	}

	let loading = $state(true);
	let error = $state<string | null>(null);
	let schedules = $state<ScheduleRow[]>([]);
	let actionProgress = $state<string | null>(null);
	let editingCron = $state<string | null>(null);
	let editCronValue = $state('');

	async function fetchData(): Promise<void> {
		error = null;
		try {
			// Fetch schedule metadata and run history in parallel
			const [scheduleList, runHistory] = await Promise.all([
				scheduleService.list(),
				workflowService.list({
					queue_name: '_duradx_internal',
					limit: 500,
					sort_desc: true,
					load_input: false,
					load_output: false
				}).catch(() => [] as Workflow[])
			]);

			// Group run history by workflow name
			const historyByName = new Map<string, Workflow[]>();
			for (const w of runHistory) {
				const name = w.workflowName || w.workflowId;
				const existing = historyByName.get(name) ?? [];
				existing.push(w);
				historyByName.set(name, existing);
			}

			// Merge schedule info with run stats
			schedules = scheduleList.map((s) => {
				const runs = historyByName.get(s.workflow_name) ?? [];
				const success = runs.filter((w) => w.status === 'SUCCESS').length;
				const errCount = runs.filter((w) => w.status === 'ERROR').length;
				const sorted = [...runs].sort(
					(a, b) => new Date(b.createdAt).getTime() - new Date(a.createdAt).getTime()
				);
				return {
					...s,
					totalRuns: runs.length,
					recentSuccess: success,
					recentError: errCount,
					lastStatus: sorted[0]?.status ?? null
				};
			});
		} catch (e) {
			error = e instanceof Error ? e.message : 'Failed to load schedules';

			// Fallback: try to load from run history only (backend may not support GET /schedules yet)
			try {
				const runHistory = await workflowService.list({
					queue_name: '_duradx_internal',
					limit: 200,
					sort_desc: true,
					load_input: false,
					load_output: false
				});
				const map = new Map<string, Workflow[]>();
				for (const w of runHistory) {
					const name = w.workflowName || w.workflowId;
					const existing = map.get(name) ?? [];
					existing.push(w);
					map.set(name, existing);
				}
				schedules = Array.from(map.entries()).map(([name, wfs]) => {
					const sorted = [...wfs].sort(
						(a, b) => new Date(b.createdAt).getTime() - new Date(a.createdAt).getTime()
					);
					return {
						name,
						workflow_name: name,
						cron_expression: '',
						paused: false,
						last_run_at: null,
						next_run_at: null,
						totalRuns: wfs.length,
						recentSuccess: wfs.filter((w) => w.status === 'SUCCESS').length,
						recentError: wfs.filter((w) => w.status === 'ERROR').length,
						lastStatus: sorted[0]?.status ?? null
					};
				});
				error = null; // Clear error since fallback worked
			} catch {
				// Keep original error
			}
		} finally {
			loading = false;
		}
	}

	let pollTimer: ReturnType<typeof setInterval> | null = null;

	$effect(() => {
		if (!browser) return;
		fetchData();
		pollTimer = setInterval(() => fetchData(), 15000);
		return () => {
			if (pollTimer) clearInterval(pollTimer);
		};
	});

	async function handlePause(name: string): Promise<void> {
		actionProgress = `Pausing ${name}...`;
		try {
			await scheduleService.pause(name);
			await fetchData();
		} catch (e) {
			error = e instanceof Error ? e.message : 'Failed to pause schedule';
		} finally {
			actionProgress = null;
		}
	}

	async function handleResume(name: string): Promise<void> {
		actionProgress = `Resuming ${name}...`;
		try {
			await scheduleService.resume(name);
			await fetchData();
		} catch (e) {
			error = e instanceof Error ? e.message : 'Failed to resume schedule';
		} finally {
			actionProgress = null;
		}
	}

	async function handleTrigger(name: string): Promise<void> {
		actionProgress = `Triggering ${name}...`;
		try {
			const result = await scheduleService.trigger(name);
			actionProgress = null;
			// Brief success feedback
			actionProgress = `Triggered: ${result.workflow_id.slice(0, 20)}...`;
			setTimeout(() => { actionProgress = null; }, 3000);
			await fetchData();
		} catch (e) {
			error = e instanceof Error ? e.message : 'Failed to trigger schedule';
			actionProgress = null;
		}
	}

	function startEditCron(name: string, currentCron: string): void {
		editingCron = name;
		editCronValue = currentCron;
	}

	function cancelEditCron(): void {
		editingCron = null;
		editCronValue = '';
	}

	async function saveCron(name: string): Promise<void> {
		if (!editCronValue.trim()) return;
		actionProgress = `Updating cron for ${name}...`;
		try {
			await scheduleService.updateCron(name, editCronValue.trim());
			editingCron = null;
			editCronValue = '';
			await fetchData();
		} catch (e) {
			error = e instanceof Error ? e.message : 'Failed to update cron expression';
		} finally {
			actionProgress = null;
		}
	}

	function cronDescription(expr: string): string {
		if (!expr) return '';
		// Simple human-readable descriptions for common patterns
		const parts = expr.trim().split(/\s+/);
		if (parts.length < 6) return expr;
		const [_sec, min, hour, dom, mon, dow] = parts;

		if (min.startsWith('*/')) return `Every ${min.slice(2)} minutes`;
		if (hour.startsWith('*/')) return `Every ${hour.slice(2)} hours`;
		if (min === '0' && hour !== '*' && dom === '*' && mon === '*' && dow === '*') return `Daily at ${hour}:00`;
		if (min === '0' && hour === '0' && dow !== '*') return `Weekly on day ${dow}`;
		if (min !== '*' && hour !== '*' && dom === '*') return `Daily at ${hour}:${min.padStart(2, '0')}`;
		return expr;
	}
</script>

<svelte:head>
	<title>Schedules - DuraDX Console</title>
</svelte:head>

<div class="space-y-6">
	<div class="flex items-center justify-between">
		<div>
			<h1 class="text-2xl font-bold text-gray-900 dark:text-gray-100">Schedules</h1>
			<p class="mt-1 text-sm text-gray-500 dark:text-gray-400">
				Manage cron-scheduled workflow executions.
				{#if actionProgress}
					<span class="ml-2 text-violet-600 dark:text-violet-400">{actionProgress}</span>
				{/if}
			</p>
		</div>
		<button
			type="button"
			class="rounded-md border border-gray-300 p-2 text-gray-500 transition-colors hover:bg-gray-50 hover:text-gray-700 disabled:opacity-40 dark:border-gray-600 dark:text-gray-400 dark:hover:bg-gray-700 dark:hover:text-gray-300"
			onclick={() => fetchData()}
			disabled={loading}
			title="Refresh"
		>
			<svg
				class="h-5 w-5 {loading ? 'animate-spin' : ''}"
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
		</button>
	</div>

	{#if error}
		<div class="rounded-md border border-red-200 bg-red-50 px-4 py-3 text-sm text-red-700 dark:border-red-800 dark:bg-red-900/20 dark:text-red-400">
			{error}
		</div>
	{/if}

	{#if loading}
		<div class="space-y-4">
			{#each Array(3) as _}
				<Card>
					<div class="flex items-center justify-between">
						<Skeleton variant="text" width="12rem" />
						<Skeleton variant="text" width="5rem" />
					</div>
				</Card>
			{/each}
		</div>
	{:else if schedules.length === 0}
		<EmptyState
			title="No scheduled workflows"
			description="Register schedules in code via ctx.schedule_workflow(). They will appear here."
			variant="default"
		/>
	{:else}
		<div class="overflow-hidden rounded-lg border border-gray-200 bg-white dark:border-gray-700 dark:bg-gray-800">
			<table class="min-w-full divide-y divide-gray-200 dark:divide-gray-700">
				<thead class="bg-gray-50 dark:bg-gray-800/50">
					<tr>
						<th class="px-4 py-3 text-left text-xs font-medium uppercase tracking-wider text-gray-500 dark:text-gray-400">Schedule</th>
						<th class="px-4 py-3 text-left text-xs font-medium uppercase tracking-wider text-gray-500 dark:text-gray-400">Cron</th>
						<th class="px-4 py-3 text-left text-xs font-medium uppercase tracking-wider text-gray-500 dark:text-gray-400">Next Run</th>
						<th class="px-4 py-3 text-left text-xs font-medium uppercase tracking-wider text-gray-500 dark:text-gray-400">Runs</th>
						<th class="px-4 py-3 text-left text-xs font-medium uppercase tracking-wider text-gray-500 dark:text-gray-400">Status</th>
						<th class="px-4 py-3 text-right text-xs font-medium uppercase tracking-wider text-gray-500 dark:text-gray-400">Actions</th>
					</tr>
				</thead>
				<tbody class="divide-y divide-gray-200 dark:divide-gray-700">
					{#each schedules as sched (sched.name)}
						<tr class="transition-colors hover:bg-gray-50 dark:hover:bg-gray-700/50">
							<td class="whitespace-nowrap px-4 py-4">
								<a
									href="/workflows?workflowName={encodeURIComponent(sched.workflow_name)}&queueName=_duradx_internal"
									class="text-sm font-medium text-violet-600 hover:underline dark:text-violet-400"
								>
									{sched.name}
								</a>
							</td>
							<td class="px-4 py-4">
								{#if editingCron === sched.name}
									<div class="flex items-center gap-2">
										<input
											type="text"
											class="w-48 rounded-md border border-violet-300 bg-white px-2 py-1 font-mono text-xs text-gray-900 focus:border-violet-500 focus:outline-none dark:border-violet-600 dark:bg-gray-700 dark:text-gray-100"
											bind:value={editCronValue}
											onkeydown={(e) => {
												if (e.key === 'Enter') saveCron(sched.name);
												if (e.key === 'Escape') cancelEditCron();
											}}
										/>
										<button
											type="button"
											class="rounded px-1.5 py-0.5 text-xs font-medium text-green-700 hover:bg-green-50 dark:text-green-400 dark:hover:bg-green-900/20"
											onclick={() => saveCron(sched.name)}
										>Save</button>
										<button
											type="button"
											class="rounded px-1.5 py-0.5 text-xs text-gray-500 hover:bg-gray-100 dark:hover:bg-gray-700"
											onclick={cancelEditCron}
										>Cancel</button>
									</div>
								{:else if sched.cron_expression}
									<button
										type="button"
										class="group text-left"
										onclick={() => startEditCron(sched.name, sched.cron_expression)}
										title="Click to edit cron expression"
									>
										<div class="text-sm text-gray-900 group-hover:text-violet-600 dark:text-gray-100 dark:group-hover:text-violet-400">{cronDescription(sched.cron_expression)}</div>
										<div class="font-mono text-xs text-gray-500 group-hover:text-violet-500 dark:text-gray-400">
											{sched.cron_expression}
											<span class="ml-1 opacity-0 group-hover:opacity-100">&#9998;</span>
										</div>
									</button>
								{:else}
									<span class="text-xs text-gray-400">—</span>
								{/if}
							</td>
							<td class="whitespace-nowrap px-4 py-4 text-sm">
								{#if sched.paused}
									<span class="text-orange-600 dark:text-orange-400">Paused</span>
								{:else if sched.next_run_at}
									<Timestamp date={new Date(sched.next_run_at)} format="relative" />
								{:else}
									<span class="text-gray-400">—</span>
								{/if}
							</td>
							<td class="whitespace-nowrap px-4 py-4 text-sm">
								<span class="text-gray-900 dark:text-gray-100">{sched.totalRuns}</span>
								{#if sched.recentSuccess > 0}
									<span class="ml-1 text-green-600 dark:text-green-400">{sched.recentSuccess} ok</span>
								{/if}
								{#if sched.recentError > 0}
									<span class="ml-1 text-red-600 dark:text-red-400">{sched.recentError} err</span>
								{/if}
							</td>
							<td class="whitespace-nowrap px-4 py-4">
								{#if sched.paused}
									<Badge variant="warning" size="sm">Paused</Badge>
								{:else}
									<Badge variant="success" size="sm">Active</Badge>
								{/if}
							</td>
							<td class="whitespace-nowrap px-4 py-4 text-right">
								<div class="flex items-center justify-end gap-2">
									{#if sched.paused}
										<button
											type="button"
											class="rounded-md border border-green-300 px-2.5 py-1 text-xs font-medium text-green-700 hover:bg-green-50 disabled:opacity-40 dark:border-green-700 dark:text-green-400 dark:hover:bg-green-900/20"
											onclick={() => handleResume(sched.name)}
											disabled={actionProgress !== null}
										>
											Resume
										</button>
									{:else}
										<button
											type="button"
											class="rounded-md border border-orange-300 px-2.5 py-1 text-xs font-medium text-orange-700 hover:bg-orange-50 disabled:opacity-40 dark:border-orange-700 dark:text-orange-400 dark:hover:bg-orange-900/20"
											onclick={() => handlePause(sched.name)}
											disabled={actionProgress !== null}
										>
											Pause
										</button>
									{/if}
									<button
										type="button"
										class="rounded-md border border-violet-300 px-2.5 py-1 text-xs font-medium text-violet-700 hover:bg-violet-50 disabled:opacity-40 dark:border-violet-700 dark:text-violet-400 dark:hover:bg-violet-900/20"
										onclick={() => handleTrigger(sched.name)}
										disabled={actionProgress !== null}
									>
										Trigger Now
									</button>
								</div>
							</td>
						</tr>
					{/each}
				</tbody>
			</table>
		</div>
	{/if}
</div>
