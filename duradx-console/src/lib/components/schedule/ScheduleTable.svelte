<script lang="ts">
	import Table from '$holocene/Table.svelte';
	import Skeleton from '$holocene/Skeleton.svelte';
	import EmptyState from '$components/common/EmptyState.svelte';
	import ScheduleRow from './ScheduleRow.svelte';

	interface ScheduleEntry {
		workflowName: string;
		cronExpr: string | null;
		totalRuns: number;
		lastRun: Date | null;
		lastRunStatus: string | null;
	}

	interface Props {
		entries: ScheduleEntry[];
		loading?: boolean;
	}

	const { entries, loading = false }: Props = $props();
</script>

<Table hoverable bordered={false} isEmpty={!loading && entries.length === 0}>
	{#snippet header()}
		<tr>
			<th class="px-4 py-3 text-left text-xs font-medium uppercase tracking-wider text-gray-500 dark:text-gray-400">Name</th>
			<th class="px-4 py-3 text-left text-xs font-medium uppercase tracking-wider text-gray-500 dark:text-gray-400">Schedule</th>
			<th class="px-4 py-3 text-left text-xs font-medium uppercase tracking-wider text-gray-500 dark:text-gray-400">Total Runs</th>
			<th class="px-4 py-3 text-left text-xs font-medium uppercase tracking-wider text-gray-500 dark:text-gray-400">Last Run</th>
			<th class="px-4 py-3 text-left text-xs font-medium uppercase tracking-wider text-gray-500 dark:text-gray-400">Next Run</th>
		</tr>
	{/snippet}

	{#snippet children()}
		{#if loading}
			{#each Array(3) as _}
				<tr>
					<td class="px-4 py-4"><Skeleton variant="text" width="10rem" /></td>
					<td class="px-4 py-4"><Skeleton variant="text" width="7rem" /></td>
					<td class="px-4 py-4"><Skeleton variant="text" width="3rem" /></td>
					<td class="px-4 py-4"><Skeleton variant="text" width="5rem" /></td>
					<td class="px-4 py-4"><Skeleton variant="text" width="5rem" /></td>
				</tr>
			{/each}
		{:else}
			{#each entries as entry (entry.workflowName)}
				<ScheduleRow {entry} />
			{/each}
		{/if}
	{/snippet}

	{#snippet empty()}
		<EmptyState
			title="No scheduled workflows"
			description="Scheduled workflows running on the internal queue will appear here."
			variant="default"
		/>
	{/snippet}
</Table>
