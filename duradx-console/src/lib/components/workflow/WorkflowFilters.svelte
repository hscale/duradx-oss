<script lang="ts">
	import Button from '$holocene/Button.svelte';
	import Input from '$holocene/Input.svelte';
	import Select from '$holocene/Select.svelte';
	import type { WorkflowStatus } from '$api/types';
	import { STATUS_CONFIG } from '$api/types';

	interface FilterState {
		status?: WorkflowStatus | '';
		workflowName?: string;
		workflowId?: string;
		queueName?: string;
		hideInternal?: boolean;
		startTime?: string;
		endTime?: string;
		executorId?: string;
	}

	interface Props {
		filters?: FilterState;
		onfilterchange?: (filters: FilterState) => void;
		onreset?: () => void;
		loading?: boolean;
	}

	const {
		filters = {},
		onfilterchange,
		onreset,
		loading = false
	}: Props = $props();

	const statusOptions = [
		{ value: '', label: 'All Statuses' },
		...Object.entries(STATUS_CONFIG).map(([value, config]) => ({
			value,
			label: config.label
		}))
	];

	let localFilters = $state<FilterState>({ hideInternal: true, ...filters });

	function handleStatusChange(event: Event): void {
		const target = event.target as HTMLSelectElement;
		localFilters.status = target.value as WorkflowStatus | '';
		emitChange();
	}

	function handleInputChange(field: keyof FilterState, value: string): void {
		localFilters[field] = value;
	}

	function handleInputBlur(): void {
		emitChange();
	}

	function handleKeydown(event: KeyboardEvent): void {
		if (event.key === 'Enter') {
			emitChange();
		}
	}

	function emitChange(): void {
		const cleanedFilters: FilterState = {};

		if (localFilters.status) cleanedFilters.status = localFilters.status;
		if (localFilters.workflowName?.trim()) cleanedFilters.workflowName = localFilters.workflowName.trim();
		if (localFilters.workflowId?.trim()) cleanedFilters.workflowId = localFilters.workflowId.trim();
		if (localFilters.queueName?.trim()) cleanedFilters.queueName = localFilters.queueName.trim();
		cleanedFilters.hideInternal = localFilters.hideInternal ?? true;
		if (localFilters.startTime) cleanedFilters.startTime = localFilters.startTime;
		if (localFilters.endTime) cleanedFilters.endTime = localFilters.endTime;
		if (localFilters.executorId?.trim()) cleanedFilters.executorId = localFilters.executorId.trim();

		onfilterchange?.(cleanedFilters);
	}

	function handleReset(): void {
		localFilters = { hideInternal: true };
		onreset?.();
	}

	const hasActiveFilters = $derived(() => {
		return !!(
			localFilters.status ||
			localFilters.workflowName?.trim() ||
			localFilters.workflowId?.trim() ||
			localFilters.queueName?.trim() ||
			localFilters.startTime ||
			localFilters.endTime ||
			localFilters.executorId?.trim()
		);
	});

	const activeFilterCount = $derived(() => {
		let count = 0;
		if (localFilters.status) count++;
		if (localFilters.workflowName?.trim()) count++;
		if (localFilters.workflowId?.trim()) count++;
		if (localFilters.queueName?.trim()) count++;
		if (localFilters.startTime) count++;
		if (localFilters.endTime) count++;
		if (localFilters.executorId?.trim()) count++;
		return count;
	});
</script>

<div class="rounded-lg border border-gray-200 bg-white p-4 dark:border-gray-700 dark:bg-gray-800">
	<div class="flex flex-wrap items-end gap-4">
		<!-- Status Filter -->
		<div class="w-full sm:w-auto sm:min-w-[160px]">
			<label for="filter-status" class="mb-1 block text-sm font-medium text-gray-700 dark:text-gray-300">
				Status
			</label>
			<select
				id="filter-status"
				class="block w-full rounded-md border border-gray-300 bg-white px-3 py-2 text-sm text-gray-900 focus:border-violet-500 focus:outline-none focus:ring-1 focus:ring-violet-500 dark:border-gray-600 dark:bg-gray-700 dark:text-gray-100"
				value={localFilters.status ?? ''}
				onchange={handleStatusChange}
				disabled={loading}
			>
				{#each statusOptions as option}
					<option value={option.value}>{option.label}</option>
				{/each}
			</select>
		</div>

		<!-- Workflow Name Filter -->
		<div class="w-full sm:w-auto sm:min-w-[200px]">
			<Input
				label="Workflow Name"
				placeholder="Filter by name..."
				value={localFilters.workflowName ?? ''}
				oninput={(e) => handleInputChange('workflowName', (e.target as HTMLInputElement).value)}
				onblur={handleInputBlur}
				onkeydown={handleKeydown}
				disabled={loading}
				size="md"
			/>
		</div>

		<!-- Workflow ID Filter -->
		<div class="w-full sm:w-auto sm:min-w-[200px]">
			<Input
				label="Workflow ID"
				placeholder="Search by ID..."
				value={localFilters.workflowId ?? ''}
				oninput={(e) => handleInputChange('workflowId', (e.target as HTMLInputElement).value)}
				onblur={handleInputBlur}
				onkeydown={handleKeydown}
				disabled={loading}
				size="md"
			/>
		</div>

		<!-- Queue Name Filter -->
		<div class="w-full sm:w-auto sm:min-w-[160px]">
			<Input
				label="Queue"
				placeholder="Filter by queue..."
				value={localFilters.queueName ?? ''}
				oninput={(e) => handleInputChange('queueName', (e.target as HTMLInputElement).value)}
				onblur={handleInputBlur}
				onkeydown={handleKeydown}
				disabled={loading}
				size="md"
			/>
		</div>

		<!-- Hide Internal Toggle -->
		<div class="flex w-full items-end sm:w-auto">
			<label class="inline-flex cursor-pointer items-center gap-2 rounded-md border border-gray-300 bg-white px-3 py-2 text-sm dark:border-gray-600 dark:bg-gray-700">
				<input
					type="checkbox"
					class="h-4 w-4 rounded border-gray-300 text-violet-600 focus:ring-violet-500 dark:border-gray-500 dark:bg-gray-600"
					checked={localFilters.hideInternal ?? true}
					onchange={(e) => {
						localFilters.hideInternal = (e.target as HTMLInputElement).checked;
						emitChange();
					}}
					disabled={loading}
				/>
				<span class="whitespace-nowrap text-gray-700 dark:text-gray-300">Hide internal</span>
			</label>
		</div>

		<!-- Executor ID Filter -->
		<div class="w-full sm:w-auto sm:min-w-[160px]">
			<Input
				label="Executor ID"
				placeholder="Filter by executor..."
				value={localFilters.executorId ?? ''}
				oninput={(e) => handleInputChange('executorId', (e.target as HTMLInputElement).value)}
				onblur={handleInputBlur}
				onkeydown={handleKeydown}
				disabled={loading}
				size="md"
			/>
		</div>

		<!-- Date Range Filters -->
		<div class="flex w-full gap-2 sm:w-auto">
			<div class="flex-1 sm:min-w-[140px]">
				<label for="filter-start-time" class="mb-1 block text-sm font-medium text-gray-700 dark:text-gray-300">
					Start Date
				</label>
				<input
					id="filter-start-time"
					type="datetime-local"
					class="block w-full rounded-md border border-gray-300 bg-white px-3 py-2 text-sm text-gray-900 focus:border-violet-500 focus:outline-none focus:ring-1 focus:ring-violet-500 dark:border-gray-600 dark:bg-gray-700 dark:text-gray-100"
					value={localFilters.startTime ?? ''}
					onchange={(e) => {
						handleInputChange('startTime', (e.target as HTMLInputElement).value);
						emitChange();
					}}
					disabled={loading}
				/>
			</div>
			<div class="flex-1 sm:min-w-[140px]">
				<label for="filter-end-time" class="mb-1 block text-sm font-medium text-gray-700 dark:text-gray-300">
					End Date
				</label>
				<input
					id="filter-end-time"
					type="datetime-local"
					class="block w-full rounded-md border border-gray-300 bg-white px-3 py-2 text-sm text-gray-900 focus:border-violet-500 focus:outline-none focus:ring-1 focus:ring-violet-500 dark:border-gray-600 dark:bg-gray-700 dark:text-gray-100"
					value={localFilters.endTime ?? ''}
					onchange={(e) => {
						handleInputChange('endTime', (e.target as HTMLInputElement).value);
						emitChange();
					}}
					disabled={loading}
				/>
			</div>
		</div>

		<!-- Actions -->
		<div class="flex items-end gap-2">
			<Button variant="primary" size="md" onclick={emitChange} disabled={loading}>
				<svg
					class="mr-1.5 h-4 w-4"
					xmlns="http://www.w3.org/2000/svg"
					fill="none"
					viewBox="0 0 24 24"
					stroke="currentColor"
					stroke-width="2"
				>
					<path stroke-linecap="round" stroke-linejoin="round" d="M21 21l-6-6m2-5a7 7 0 11-14 0 7 7 0 0114 0z" />
				</svg>
				Search
			</Button>

			{#if hasActiveFilters()}
				<Button variant="ghost" size="md" onclick={handleReset} disabled={loading}>
					<svg
						class="mr-1.5 h-4 w-4"
						xmlns="http://www.w3.org/2000/svg"
						fill="none"
						viewBox="0 0 24 24"
						stroke="currentColor"
						stroke-width="2"
					>
						<path stroke-linecap="round" stroke-linejoin="round" d="M6 18L18 6M6 6l12 12" />
					</svg>
					Clear ({activeFilterCount()})
				</Button>
			{/if}
		</div>
	</div>

	<!-- Active Filters Summary -->
	{#if hasActiveFilters()}
		<div class="mt-3 flex flex-wrap items-center gap-2 border-t border-gray-200 pt-3 dark:border-gray-700">
			<span class="text-xs text-gray-500 dark:text-gray-400">Active filters:</span>
			{#if localFilters.status}
				<span class="inline-flex items-center rounded-full bg-violet-100 px-2 py-0.5 text-xs font-medium text-violet-800 dark:bg-violet-900 dark:text-violet-200">
					Status: {STATUS_CONFIG[localFilters.status]?.label ?? localFilters.status}
				</span>
			{/if}
			{#if localFilters.workflowName?.trim()}
				<span class="inline-flex items-center rounded-full bg-gray-100 px-2 py-0.5 text-xs font-medium text-gray-800 dark:bg-gray-700 dark:text-gray-200">
					Name: {localFilters.workflowName}
				</span>
			{/if}
			{#if localFilters.workflowId?.trim()}
				<span class="inline-flex items-center rounded-full bg-gray-100 px-2 py-0.5 text-xs font-medium text-gray-800 dark:bg-gray-700 dark:text-gray-200">
					ID: {localFilters.workflowId.slice(0, 12)}...
				</span>
			{/if}
			{#if localFilters.queueName?.trim()}
				<span class="inline-flex items-center rounded-full bg-green-100 px-2 py-0.5 text-xs font-medium text-green-800 dark:bg-green-900 dark:text-green-200">
					Queue: {localFilters.queueName}
				</span>
			{/if}
			{#if localFilters.startTime || localFilters.endTime}
				<span class="inline-flex items-center rounded-full bg-purple-100 px-2 py-0.5 text-xs font-medium text-purple-800 dark:bg-purple-900 dark:text-purple-200">
					Date range
				</span>
			{/if}
			{#if localFilters.executorId?.trim()}
				<span class="inline-flex items-center rounded-full bg-orange-100 px-2 py-0.5 text-xs font-medium text-orange-800 dark:bg-orange-900 dark:text-orange-200">
					Executor: {localFilters.executorId}
				</span>
			{/if}
		</div>
	{/if}
</div>