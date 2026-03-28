<script lang="ts">
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { browser } from '$app/environment';
	import WorkflowFilters from '$components/workflow/WorkflowFilters.svelte';
	import WorkflowTable from '$components/workflow/WorkflowTable.svelte';
	import BulkActions from '$components/workflow/BulkActions.svelte';
	import RunWorkflowModal from '$components/workflow/RunWorkflowModal.svelte';
	import Pagination from '$components/common/Pagination.svelte';
	import Button from '$holocene/Button.svelte';
	import type { WorkflowStatus } from '$api/types';
	import type { Workflow } from '$types/workflow';
	import { workflowsStore } from '$stores/workflows.svelte';

	let selectedIds = $state<Set<string>>(new Set());
	let runModalOpen = $state(false);
	let pollTimer: ReturnType<typeof setInterval> | null = null;

	// Read initial filters from URL on mount + start polling
	$effect(() => {
		if (!browser) return;
		const urlParams = page.url.searchParams;
		const statusParam = urlParams.get('status');
		if (statusParam && isValidStatus(statusParam)) {
			workflowsStore.setFilters({ status: statusParam as WorkflowStatus });
		}
		workflowsStore.fetch();

		// Auto-refresh every 10s
		pollTimer = setInterval(() => {
			workflowsStore.refresh();
		}, 10000);

		return () => {
			if (pollTimer) clearInterval(pollTimer);
		};
	});

	function isValidStatus(status: string): boolean {
		return ['PENDING', 'ENQUEUED', 'RUNNING', 'SUCCESS', 'ERROR', 'CANCELLED', 'RETRYING'].includes(status);
	}

	interface FilterState {
		status?: WorkflowStatus | '';
		workflowName?: string;
		workflowId?: string;
		queueName?: string;
		hideInternal?: boolean;
	}

	function handleFilterChange(newFilters: FilterState): void {
		workflowsStore.setFilters({
			status: (newFilters.status as WorkflowStatus) || null,
			workflowName: newFilters.workflowName ?? '',
			workflowIdPrefix: newFilters.workflowId ?? '',
			queueName: newFilters.queueName ?? '',
			hideInternal: newFilters.hideInternal ?? true
		});
		workflowsStore.fetch();
	}

	function handleFilterReset(): void {
		workflowsStore.clearFilters();
		workflowsStore.fetch();
	}

	function handleRowClick(workflow: Workflow): void {
		goto(`/workflows/${workflow.workflowId}`);
	}

	function handleSelect(ids: Set<string>): void {
		selectedIds = ids;
	}

	async function handleBulkComplete(): Promise<void> {
		selectedIds = new Set();
		await workflowsStore.refresh();
	}

	function handlePageChange(newPage: number): void {
		workflowsStore.setPage(newPage);
		workflowsStore.fetch();
	}

	function handlePageSizeChange(newSize: number): void {
		workflowsStore.setPageSize(newSize);
		workflowsStore.fetch();
	}

	async function handleRefresh(): Promise<void> {
		await workflowsStore.refresh();
	}

	function handleRunSuccess(workflowId: string): void {
		runModalOpen = false;
		goto(`/workflows/${workflowId}`);
	}
</script>

<svelte:head>
	<title>Workflows - DuraDX Console</title>
</svelte:head>

<div class="space-y-6">
	<!-- Page Header -->
	<div class="flex items-center justify-between">
		<div>
			<h1 class="text-2xl font-bold text-gray-900 dark:text-gray-100">Workflows</h1>
			<p class="mt-1 text-sm text-gray-500 dark:text-gray-400">
				View and manage all workflow executions
			</p>
		</div>
		<div class="flex items-center gap-3">
			<Button variant="primary" size="sm" onclick={() => (runModalOpen = true)}>
				<svg
					class="mr-1.5 h-4 w-4"
					xmlns="http://www.w3.org/2000/svg"
					fill="none"
					viewBox="0 0 24 24"
					stroke="currentColor"
					stroke-width="2"
				>
					<path stroke-linecap="round" stroke-linejoin="round" d="M14.752 11.168l-3.197-2.132A1 1 0 0010 9.87v4.263a1 1 0 001.555.832l3.197-2.132a1 1 0 000-1.664z" />
					<path stroke-linecap="round" stroke-linejoin="round" d="M21 12a9 9 0 11-18 0 9 9 0 0118 0z" />
				</svg>
				Run Workflow
			</Button>
			<Button variant="secondary" size="sm" onclick={handleRefresh} disabled={workflowsStore.loading}>
				<svg
					class="mr-1.5 h-4 w-4 {workflowsStore.loading ? 'animate-spin' : ''}"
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
				Refresh
			</Button>
		</div>
	</div>

	<!-- Error banner -->
	{#if workflowsStore.error}
		<div class="rounded-md border border-red-200 bg-red-50 px-4 py-3 text-sm text-red-700 dark:border-red-800 dark:bg-red-900/20 dark:text-red-400">
			{workflowsStore.error}
		</div>
	{/if}

	<!-- Filters -->
	<WorkflowFilters
		onfilterchange={handleFilterChange}
		onreset={handleFilterReset}
		loading={workflowsStore.loading}
	/>

	<!-- Results Count -->
	<div class="flex items-center justify-between">
		<p class="text-sm text-gray-500 dark:text-gray-400">
			{workflowsStore.total} workflow{workflowsStore.total !== 1 ? 's' : ''} found
		</p>
	</div>

	<!-- Workflow Table -->
	<div class="overflow-hidden rounded-lg border border-gray-200 bg-white dark:border-gray-700 dark:bg-gray-800">
		<WorkflowTable
			workflows={workflowsStore.workflows}
			loading={workflowsStore.loading}
			selectable={true}
			{selectedIds}
			onrowclick={handleRowClick}
			onselect={handleSelect}
		/>

		<!-- Pagination -->
		{#if workflowsStore.total > 0}
			<Pagination
				pagination={workflowsStore.pagination}
				onpagechange={handlePageChange}
				onpagesizechange={handlePageSizeChange}
			/>
		{/if}
	</div>

	<!-- Bulk Actions Bar -->
	<BulkActions
		{selectedIds}
		workflows={workflowsStore.workflows}
		onclear={() => (selectedIds = new Set())}
		oncomplete={handleBulkComplete}
	/>

	<!-- Run Workflow Modal -->
	<RunWorkflowModal
		open={runModalOpen}
		onclose={() => (runModalOpen = false)}
		onsuccess={handleRunSuccess}
	/>
</div>