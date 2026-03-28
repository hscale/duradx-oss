<script lang="ts">
	import StatusBadge from '$components/common/StatusBadge.svelte';
	import Timestamp from '$components/common/Timestamp.svelte';
	import type { Workflow } from '$types/workflow';

	interface Props {
		workflow: Workflow;
		compact?: boolean;
		selectable?: boolean;
		selected?: boolean;
		onselect?: (id: string, checked: boolean) => void;
		onclick?: (workflow: Workflow) => void;
	}

	const { workflow, compact = false, selectable = false, selected = false, onselect, onclick }: Props = $props();

	function handleClick(): void {
		onclick?.(workflow);
	}

	function handleKeydown(event: KeyboardEvent): void {
		if (event.key === 'Enter' || event.key === ' ') {
			event.preventDefault();
			handleClick();
		}
	}

	const truncatedId = $derived(
		workflow.workflowId.length > 16
			? `${workflow.workflowId.slice(0, 8)}...${workflow.workflowId.slice(-4)}`
			: workflow.workflowId
	);

	const displayName = $derived(workflow.applicationId || workflow.workflowName || workflow.workflowId);
</script>

<tr
	class="transition-colors hover:bg-gray-50 dark:hover:bg-gray-700/50 {selectable ? '' : 'cursor-pointer'} {selected ? 'bg-violet-50 dark:bg-violet-900/10' : ''}"
	onclick={selectable ? undefined : handleClick}
	onkeydown={selectable ? undefined : handleKeydown}
	tabindex={selectable ? undefined : 0}
	role={selectable ? undefined : 'button'}
>
	<!-- Checkbox (when selectable) -->
	{#if selectable}
		<td class="whitespace-nowrap {compact ? 'px-3 py-2' : 'px-4 py-4'}" onclick={(e) => e.stopPropagation()}>
			<input
				type="checkbox"
				checked={selected}
				onchange={(e) => onselect?.(workflow.workflowId, (e.target as HTMLInputElement).checked)}
				class="h-4 w-4 rounded border-gray-300 text-violet-600 focus:ring-violet-500 dark:border-gray-600 dark:bg-gray-700"
				aria-label="Select workflow"
			/>
		</td>
	{/if}

	<!-- Workflow ID -->
	<td class="whitespace-nowrap {compact ? 'px-3 py-2' : 'px-4 py-4'}">
		<div class="flex flex-col">
			<a
				href="/workflows/{workflow.workflowId}"
				class="font-mono text-sm text-violet-600 hover:text-violet-700 hover:underline dark:text-violet-400 dark:hover:text-violet-300"
				title={workflow.workflowId}
				onclick={(e) => e.stopPropagation()}
			>
				{truncatedId}
			</a>
		</div>
	</td>

	<!-- Workflow Name -->
	<td class="whitespace-nowrap {compact ? 'px-3 py-2' : 'px-4 py-4'}">
		<span
			class="text-sm font-medium text-gray-900 dark:text-gray-100"
			title={displayName}
		>
			{displayName}
		</span>
	</td>

	<!-- Status -->
	<td class="whitespace-nowrap {compact ? 'px-3 py-2' : 'px-4 py-4'}">
		<StatusBadge status={workflow.status} size={compact ? 'sm' : 'md'} />
	</td>

	<!-- Queue -->
	<td class="whitespace-nowrap {compact ? 'px-3 py-2' : 'px-4 py-4'}">
		{#if workflow.queueName}
			<span
				class="inline-flex items-center rounded-md bg-gray-100 px-2 py-1 text-xs font-medium text-gray-700 dark:bg-gray-700 dark:text-gray-300"
			>
				{workflow.queueName}
			</span>
		{:else}
			<span class="text-sm text-gray-400 dark:text-gray-500">-</span>
		{/if}
	</td>

	<!-- Created At -->
	<td class="whitespace-nowrap {compact ? 'px-3 py-2' : 'px-4 py-4'}">
		<Timestamp date={workflow.createdAt} format="relative" {compact} />
	</td>

	<!-- Updated At -->
	<td class="whitespace-nowrap {compact ? 'px-3 py-2' : 'px-4 py-4'}">
		<Timestamp date={workflow.updatedAt} format="relative" {compact} />
	</td>

	<!-- Actions -->
	<td class="whitespace-nowrap {compact ? 'px-3 py-2' : 'px-4 py-4'} text-right">
		<a
			href="/workflows/{workflow.workflowId}"
			class="inline-flex items-center gap-1 text-sm text-gray-500 hover:text-gray-700 dark:text-gray-400 dark:hover:text-gray-300"
			onclick={(e) => e.stopPropagation()}
		>
			<span class="hidden sm:inline">View</span>
			<svg
				class="h-4 w-4"
				xmlns="http://www.w3.org/2000/svg"
				fill="none"
				viewBox="0 0 24 24"
				stroke="currentColor"
				stroke-width="2"
			>
				<path stroke-linecap="round" stroke-linejoin="round" d="M9 5l7 7-7 7" />
			</svg>
		</a>
	</td>
</tr>