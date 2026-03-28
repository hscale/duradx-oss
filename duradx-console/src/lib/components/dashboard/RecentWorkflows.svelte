<script lang="ts">
	import Card from '$holocene/Card.svelte';
	import Skeleton from '$holocene/Skeleton.svelte';
	import StatusBadge from '$components/common/StatusBadge.svelte';
	import Timestamp from '$components/common/Timestamp.svelte';
	import EmptyState from '$components/common/EmptyState.svelte';
	import type { Workflow } from '$types/workflow';

	interface Props {
		workflows?: Workflow[];
		loading?: boolean;
		limit?: number;
	}

	const { workflows = [], loading = false, limit = 10 }: Props = $props();

	const displayedWorkflows = $derived(workflows.slice(0, limit));
</script>

<div class="space-y-4">
	<div class="flex items-center justify-between">
		<h2 class="text-lg font-semibold text-gray-900 dark:text-gray-100">Recent Workflows</h2>
		<a
			href="/workflows"
			class="text-sm font-medium text-violet-600 hover:text-violet-700 dark:text-violet-400 dark:hover:text-violet-300"
		>
			View all
		</a>
	</div>

	<Card padding="none">
		{#if loading}
			<div class="divide-y divide-gray-200 dark:divide-gray-700">
				{#each Array(5) as _}
					<div class="flex items-center justify-between px-4 py-3">
						<div class="flex-1 space-y-2">
							<Skeleton variant="text" width="60%" />
							<Skeleton variant="text" width="40%" height="0.75rem" />
						</div>
						<Skeleton variant="rounded" width="5rem" height="1.5rem" />
					</div>
				{/each}
			</div>
		{:else if displayedWorkflows.length === 0}
			<EmptyState
				title="No workflows yet"
				description="Workflows will appear here once they are created."
				variant="default"
			/>
		{:else}
			<div class="divide-y divide-gray-200 dark:divide-gray-700">
				{#each displayedWorkflows as workflow (workflow.workflowId)}
					<a
						href="/workflows/{workflow.workflowId}"
						class="flex items-center justify-between px-4 py-3 transition-colors hover:bg-gray-50 dark:hover:bg-gray-700/50"
					>
						<div class="min-w-0 flex-1">
							<div class="flex items-center gap-2">
								<span
									class="truncate text-sm font-medium text-gray-900 dark:text-gray-100"
									title={workflow.workflowId}
								>
									{workflow.workflowName || workflow.workflowId}
								</span>
								{#if workflow.queueName && workflow.queueName !== 'default'}
									<span
										class="rounded bg-gray-100 px-1.5 py-0.5 text-xs text-gray-600 dark:bg-gray-700 dark:text-gray-400"
									>
										{workflow.queueName}
									</span>
								{/if}
							</div>
							<div class="mt-1 flex items-center gap-2 text-xs text-gray-500 dark:text-gray-400">
								<span class="truncate font-mono" title={workflow.workflowId}>
									{workflow.workflowId.slice(0, 8)}...
								</span>
								<span>•</span>
								<Timestamp date={workflow.createdAt} format="relative" compact />
							</div>
						</div>
						<div class="ml-4 flex-shrink-0">
							<StatusBadge status={workflow.status} size="sm" />
						</div>
					</a>
				{/each}
			</div>

			{#if workflows.length > limit}
				<div
					class="border-t border-gray-200 bg-gray-50 px-4 py-2 text-center dark:border-gray-700 dark:bg-gray-800/50"
				>
					<a
						href="/workflows"
						class="text-sm text-violet-600 hover:text-violet-700 dark:text-violet-400 dark:hover:text-violet-300"
					>
						View {workflows.length - limit} more workflows
					</a>
				</div>
			{/if}
		{/if}
	</Card>
</div>