<script lang="ts">
	import Timestamp from '$components/common/Timestamp.svelte';
	import { formatCron, parseNextRun } from '$utilities/cron';

	interface ScheduleEntry {
		workflowName: string;
		cronExpr: string | null;
		totalRuns: number;
		lastRun: Date | null;
		lastRunStatus: string | null;
	}

	interface Props {
		entry: ScheduleEntry;
	}

	const { entry }: Props = $props();

	const nextRun = $derived(
		entry.cronExpr ? parseNextRun(entry.cronExpr) : null
	);
	const cronLabel = $derived(
		entry.cronExpr ? formatCron(entry.cronExpr) : 'Unknown'
	);
	const encodedName = $derived(encodeURIComponent(entry.workflowName));
</script>

<tr class="transition-colors hover:bg-gray-50 dark:hover:bg-gray-700/50">
	<td class="whitespace-nowrap px-4 py-4">
		<a
			href="/workflows?workflowName={encodedName}&queueName=_duradx_internal"
			class="text-sm font-medium text-violet-600 hover:underline dark:text-violet-400"
		>
			{entry.workflowName}
		</a>
	</td>
	<td class="whitespace-nowrap px-4 py-4">
		<span class="font-mono text-sm text-gray-700 dark:text-gray-300" title={entry.cronExpr ?? undefined}>
			{cronLabel}
		</span>
	</td>
	<td class="whitespace-nowrap px-4 py-4 text-sm text-gray-600 dark:text-gray-400">
		{entry.totalRuns}
	</td>
	<td class="whitespace-nowrap px-4 py-4">
		{#if entry.lastRun}
			<Timestamp date={entry.lastRun} format="relative" />
		{:else}
			<span class="text-sm text-gray-400">Never</span>
		{/if}
	</td>
	<td class="whitespace-nowrap px-4 py-4">
		{#if nextRun}
			<Timestamp date={nextRun} format="relative" />
		{:else}
			<span class="text-sm text-gray-400">-</span>
		{/if}
	</td>
</tr>
