<script lang="ts">
	import Table from '$holocene/Table.svelte';
	import Skeleton from '$holocene/Skeleton.svelte';
	import EmptyState from '$components/common/EmptyState.svelte';
	import WorkflowRow from './WorkflowRow.svelte';
	import type { Workflow } from '$types/workflow';

	type SortField = 'createdAt' | 'updatedAt' | 'workflowName' | 'status';
	type SortDirection = 'asc' | 'desc';

	interface Props {
		workflows?: Workflow[];
		loading?: boolean;
		compact?: boolean;
		selectable?: boolean;
		selectedIds?: Set<string>;
		sortField?: SortField;
		sortDirection?: SortDirection;
		onrowclick?: (workflow: Workflow) => void;
		onselect?: (ids: Set<string>) => void;
		onsort?: (field: SortField, direction: SortDirection) => void;
	}

	const {
		workflows = [],
		loading = false,
		compact = false,
		selectable = false,
		selectedIds = new Set<string>(),
		sortField = 'createdAt',
		sortDirection = 'desc',
		onrowclick,
		onselect,
		onsort
	}: Props = $props();

	const allChecked = $derived(workflows.length > 0 && workflows.every((w) => selectedIds.has(w.workflowId)));
	const someChecked = $derived(workflows.some((w) => selectedIds.has(w.workflowId)));

	function handleSelectAll(e: Event): void {
		const checked = (e.target as HTMLInputElement).checked;
		const next = new Set(selectedIds);
		for (const w of workflows) {
			if (checked) next.add(w.workflowId);
			else next.delete(w.workflowId);
		}
		onselect?.(next);
	}

	function handleSelectOne(id: string, checked: boolean): void {
		const next = new Set(selectedIds);
		if (checked) next.add(id);
		else next.delete(id);
		onselect?.(next);
	}

	function handleSort(field: SortField): void {
		const newDirection = sortField === field && sortDirection === 'desc' ? 'asc' : 'desc';
		onsort?.(field, newDirection);
	}

	function getSortIcon(field: SortField): string {
		if (sortField !== field) {
			return 'M7 16V4m0 0L3 8m4-4l4 4m6 0v12m0 0l4-4m-4 4l-4-4';
		}
		return sortDirection === 'asc'
			? 'M5 15l7-7 7 7'
			: 'M19 9l-7 7-7-7';
	}

	const headerClass = $derived(
		compact
			? 'px-3 py-2 text-left text-xs font-medium uppercase tracking-wider text-gray-500 dark:text-gray-400'
			: 'px-4 py-3 text-left text-xs font-medium uppercase tracking-wider text-gray-500 dark:text-gray-400'
	);
</script>

<Table hoverable bordered={false} isEmpty={!loading && workflows.length === 0}>
	{#snippet header()}
		<tr>
			{#if selectable}
				<th class="{headerClass} w-10">
					<input
						type="checkbox"
						checked={allChecked}
						indeterminate={someChecked && !allChecked}
						onchange={handleSelectAll}
						class="h-4 w-4 rounded border-gray-300 text-violet-600 focus:ring-violet-500 dark:border-gray-600 dark:bg-gray-700"
						aria-label="Select all"
					/>
				</th>
			{/if}
			<th
				class="{headerClass} cursor-pointer select-none"
				onclick={() => handleSort('createdAt')}
			>
				<div class="flex items-center gap-1">
					<span>ID</span>
				</div>
			</th>
			<th
				class="{headerClass} cursor-pointer select-none"
				onclick={() => handleSort('workflowName')}
			>
				<div class="flex items-center gap-1">
					<span>Name</span>
					<svg
						class="h-4 w-4 text-gray-400"
						xmlns="http://www.w3.org/2000/svg"
						fill="none"
						viewBox="0 0 24 24"
						stroke="currentColor"
						stroke-width="2"
					>
						<path stroke-linecap="round" stroke-linejoin="round" d={getSortIcon('workflowName')} />
					</svg>
				</div>
			</th>
			<th
				class="{headerClass} cursor-pointer select-none"
				onclick={() => handleSort('status')}
			>
				<div class="flex items-center gap-1">
					<span>Status</span>
					<svg
						class="h-4 w-4 text-gray-400"
						xmlns="http://www.w3.org/2000/svg"
						fill="none"
						viewBox="0 0 24 24"
						stroke="currentColor"
						stroke-width="2"
					>
						<path stroke-linecap="round" stroke-linejoin="round" d={getSortIcon('status')} />
					</svg>
				</div>
			</th>
			<th class={headerClass}>Queue</th>
			<th
				class="{headerClass} cursor-pointer select-none"
				onclick={() => handleSort('createdAt')}
			>
				<div class="flex items-center gap-1">
					<span>Created</span>
					<svg
						class="h-4 w-4 text-gray-400"
						xmlns="http://www.w3.org/2000/svg"
						fill="none"
						viewBox="0 0 24 24"
						stroke="currentColor"
						stroke-width="2"
					>
						<path stroke-linecap="round" stroke-linejoin="round" d={getSortIcon('createdAt')} />
					</svg>
				</div>
			</th>
			<th
				class="{headerClass} cursor-pointer select-none"
				onclick={() => handleSort('updatedAt')}
			>
				<div class="flex items-center gap-1">
					<span>Updated</span>
					<svg
						class="h-4 w-4 text-gray-400"
						xmlns="http://www.w3.org/2000/svg"
						fill="none"
						viewBox="0 0 24 24"
						stroke="currentColor"
						stroke-width="2"
					>
						<path stroke-linecap="round" stroke-linejoin="round" d={getSortIcon('updatedAt')} />
					</svg>
				</div>
			</th>
			<th class="{headerClass} text-right">
				<span class="sr-only">Actions</span>
			</th>
		</tr>
	{/snippet}

	{#snippet children()}
		{#if loading}
			{#each Array(5) as _}
				<tr>
					{#if selectable}<td class="px-4 py-4"><Skeleton variant="rounded" width="1rem" height="1rem" /></td>{/if}
					<td class="px-4 py-4"><Skeleton variant="text" width="8rem" /></td>
					<td class="px-4 py-4"><Skeleton variant="text" width="10rem" /></td>
					<td class="px-4 py-4"><Skeleton variant="rounded" width="5rem" height="1.5rem" /></td>
					<td class="px-4 py-4"><Skeleton variant="text" width="6rem" /></td>
					<td class="px-4 py-4"><Skeleton variant="text" width="5rem" /></td>
					<td class="px-4 py-4"><Skeleton variant="text" width="5rem" /></td>
					<td class="px-4 py-4"><Skeleton variant="text" width="3rem" /></td>
				</tr>
			{/each}
		{:else}
			{#each workflows as workflow (workflow.workflowId)}
				<WorkflowRow
					{workflow}
					{compact}
					{selectable}
					selected={selectedIds.has(workflow.workflowId)}
					onselect={handleSelectOne}
					onclick={selectable ? undefined : onrowclick}
				/>
			{/each}
		{/if}
	{/snippet}

	{#snippet empty()}
		<EmptyState
			title="No workflows found"
			description="No workflows match your current filters. Try adjusting your search criteria."
			variant="search"
			actionLabel="Clear Filters"
		/>
	{/snippet}
</Table>