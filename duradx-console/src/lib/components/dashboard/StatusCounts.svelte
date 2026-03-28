<script lang="ts">
	import Badge from '$holocene/Badge.svelte';
	import Card from '$holocene/Card.svelte';
	import Skeleton from '$holocene/Skeleton.svelte';
	import type { WorkflowStatus } from '$api/types';
	import { STATUS_CONFIG } from '$api/types';

	interface StatusCount {
		status: WorkflowStatus;
		count: number;
	}

	interface Props {
		counts?: StatusCount[];
		loading?: boolean;
		total?: number;
	}

	const { counts = [], loading = false, total = 0 }: Props = $props();

	const statusOrder: WorkflowStatus[] = [
		'RUNNING',
		'PENDING',
		'ENQUEUED',
		'SUCCESS',
		'ERROR',
		'CANCELLED',
		'RETRYING'
	];

	const sortedCounts = $derived(() => {
		return statusOrder
			.map((status) => {
				const found = counts.find((c) => c.status === status);
				return {
					status,
					count: found?.count ?? 0
				};
			})
			.filter((c) => c.count > 0 || statusOrder.indexOf(c.status) < 4);
	});

	type BadgeVariant = 'default' | 'primary' | 'success' | 'warning' | 'error' | 'info';

	const statusToBadgeVariant: Record<WorkflowStatus, BadgeVariant> = {
		PENDING: 'default',
		ENQUEUED: 'primary',
		RUNNING: 'info',
		SUCCESS: 'success',
		ERROR: 'error',
		CANCELLED: 'warning',
		RETRYING: 'warning'
	};

	const statusColors: Record<WorkflowStatus, string> = {
		PENDING: 'bg-gray-100 dark:bg-gray-700 border-gray-200 dark:border-gray-600',
		ENQUEUED: 'bg-violet-50 dark:bg-violet-900/20 border-violet-200 dark:border-violet-800',
		RUNNING: 'bg-cyan-50 dark:bg-cyan-900/20 border-cyan-200 dark:border-cyan-800',
		SUCCESS: 'bg-green-50 dark:bg-green-900/20 border-green-200 dark:border-green-800',
		ERROR: 'bg-red-50 dark:bg-red-900/20 border-red-200 dark:border-red-800',
		CANCELLED: 'bg-orange-50 dark:bg-orange-900/20 border-orange-200 dark:border-orange-800',
		RETRYING: 'bg-yellow-50 dark:bg-yellow-900/20 border-yellow-200 dark:border-yellow-800'
	};

	const statusTextColors: Record<WorkflowStatus, string> = {
		PENDING: 'text-gray-700 dark:text-gray-300',
		ENQUEUED: 'text-violet-700 dark:text-violet-300',
		RUNNING: 'text-cyan-700 dark:text-cyan-300',
		SUCCESS: 'text-green-700 dark:text-green-300',
		ERROR: 'text-red-700 dark:text-red-300',
		CANCELLED: 'text-orange-700 dark:text-orange-300',
		RETRYING: 'text-yellow-700 dark:text-yellow-300'
	};
</script>

<div class="space-y-4">
	<div class="flex items-center justify-between">
		<h2 class="text-lg font-semibold text-gray-900 dark:text-gray-100">Workflow Status</h2>
		{#if !loading}
			<span class="text-sm text-gray-500 dark:text-gray-400">
				{total.toLocaleString()} total
			</span>
		{/if}
	</div>

	{#if loading}
		<div class="grid grid-cols-2 gap-3 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-7">
			{#each Array(7) as _}
				<Skeleton variant="rounded" height="5rem" />
			{/each}
		</div>
	{:else}
		<div class="grid grid-cols-2 gap-3 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-7">
			{#each sortedCounts() as item (item.status)}
				{@const config = STATUS_CONFIG[item.status]}
				<div
					class="flex flex-col items-center rounded-lg border p-4 transition-shadow hover:shadow-md {statusColors[
						item.status
					]}"
				>
					<span class="text-2xl font-bold {statusTextColors[item.status]}">
						{item.count.toLocaleString()}
					</span>
					<Badge variant={statusToBadgeVariant[item.status]} size="sm">
						{config.label}
					</Badge>
				</div>
			{/each}
		</div>
	{/if}
</div>