<script lang="ts">
	import { workflowService } from '$services/workflow';
	import type { Workflow } from '$types/workflow';

	interface Props {
		selectedIds: Set<string>;
		workflows: Workflow[];
		onclear: () => void;
		oncomplete: () => void;
	}

	const { selectedIds, workflows, onclear, oncomplete }: Props = $props();

	let progress = $state<string | null>(null);
	let operationError = $state<string | null>(null);

	const selectedWorkflows = $derived(
		workflows.filter((w) => selectedIds.has(w.workflowId))
	);

	const cancellable = $derived(
		selectedWorkflows.filter(
			(w) => w.status === 'RUNNING' || w.status === 'PENDING' || w.status === 'ENQUEUED'
		)
	);

	const resumable = $derived(
		selectedWorkflows.filter((w) => w.status === 'ERROR' || w.status === 'CANCELLED')
	);

	async function handleCancel(): Promise<void> {
		if (!confirm(`Cancel ${cancellable.length} workflow(s)?`)) return;
		operationError = null;
		let done = 0;
		let errors = 0;
		for (const w of cancellable) {
			progress = `Cancelling ${++done} / ${cancellable.length}`;
			try {
				await workflowService.cancel(w.workflowId);
			} catch {
				errors++;
			}
		}
		progress = null;
		if (errors > 0) operationError = `${errors} workflow(s) failed to cancel`;
		oncomplete();
	}

	async function handleResume(): Promise<void> {
		if (!confirm(`Resume ${resumable.length} workflow(s)?`)) return;
		operationError = null;
		let done = 0;
		let errors = 0;
		for (const w of resumable) {
			progress = `Resuming ${++done} / ${resumable.length}`;
			try {
				await workflowService.resume(w.workflowId);
			} catch {
				errors++;
			}
		}
		progress = null;
		if (errors > 0) operationError = `${errors} workflow(s) failed to resume`;
		oncomplete();
	}
</script>

{#if selectedIds.size > 0}
	<div class="fixed bottom-0 left-0 right-0 z-40 border-t border-gray-200 bg-white shadow-lg dark:border-gray-700 dark:bg-gray-900">
		<div class="mx-auto flex max-w-7xl items-center justify-between px-4 py-3 sm:px-6 lg:px-8">
			<div class="flex items-center gap-4">
				<span class="text-sm font-medium text-gray-700 dark:text-gray-300">
					{selectedIds.size} selected
				</span>
				{#if progress}
					<span class="text-xs text-violet-600 dark:text-violet-400">{progress}</span>
				{/if}
				{#if operationError}
					<span class="text-xs text-red-600 dark:text-red-400">{operationError}</span>
				{/if}
			</div>

			<div class="flex items-center gap-2">
				{#if cancellable.length > 0}
					<button
						type="button"
						onclick={handleCancel}
						disabled={progress !== null}
						class="rounded-md border border-red-300 px-3 py-1.5 text-sm font-medium text-red-700 hover:bg-red-50 disabled:opacity-40 dark:border-red-700 dark:text-red-400 dark:hover:bg-red-900/20"
					>
						Cancel ({cancellable.length})
					</button>
				{/if}
				{#if resumable.length > 0}
					<button
						type="button"
						onclick={handleResume}
						disabled={progress !== null}
						class="rounded-md border border-violet-300 px-3 py-1.5 text-sm font-medium text-violet-700 hover:bg-violet-50 disabled:opacity-40 dark:border-violet-700 dark:text-violet-400 dark:hover:bg-violet-900/20"
					>
						Resume ({resumable.length})
					</button>
				{/if}
				<button
					type="button"
					onclick={onclear}
					disabled={progress !== null}
					class="rounded-md px-3 py-1.5 text-sm font-medium text-gray-500 hover:bg-gray-100 disabled:opacity-40 dark:hover:bg-gray-800"
				>
					Clear selection
				</button>
			</div>
		</div>
	</div>
{/if}
