<script lang="ts">
	import { workflowService } from '$services/workflow';
	import type { Step } from '$types/workflow';

	interface Props {
		workflowId: string;
		steps: Step[];
		open: boolean;
		onclose: () => void;
		onsuccess: (newId: string) => void;
	}

	const { workflowId, steps, open, onclose, onsuccess }: Props = $props();

	let selectedStep = $state(0);
	let newWorkflowId = $state('');
	let submitting = $state(false);
	let submitError = $state<string | null>(null);

	$effect(() => {
		if (open) {
			selectedStep = 0;
			newWorkflowId = '';
			submitError = null;
		}
	});

	async function handleSubmit(): Promise<void> {
		submitting = true;
		submitError = null;
		try {
			const newId = await workflowService.fork(workflowId, {
				start_step: selectedStep > 0 ? selectedStep : undefined,
				new_workflow_id: newWorkflowId.trim() || undefined
			});
			onsuccess(newId);
		} catch (e) {
			submitError = e instanceof Error ? e.message : 'Fork failed';
		} finally {
			submitting = false;
		}
	}

	function handleBackdropClick(): void {
		if (!submitting) onclose();
	}

	function handleKeydown(e: KeyboardEvent): void {
		if (e.key === 'Escape' && !submitting) onclose();
	}
</script>

<svelte:window onkeydown={handleKeydown} />

{#if open}
	<div
		class="fixed inset-0 z-50 flex items-center justify-center bg-black/50"
		role="presentation"
		onclick={handleBackdropClick}
	>
		<div
			class="w-full max-w-md rounded-xl bg-white p-6 shadow-2xl dark:bg-gray-800"
			role="dialog"
			aria-modal="true"
			aria-label="Fork workflow"
			onclick={(e) => e.stopPropagation()}
		>
			<div class="mb-4 flex items-center justify-between">
				<h2 class="text-lg font-semibold text-gray-900 dark:text-white">Fork Workflow</h2>
				<button
					type="button"
					onclick={onclose}
					disabled={submitting}
					class="text-gray-400 hover:text-gray-600 disabled:opacity-40 dark:hover:text-gray-300"
					aria-label="Close"
				>
					<svg class="h-5 w-5" xmlns="http://www.w3.org/2000/svg" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2">
						<path stroke-linecap="round" stroke-linejoin="round" d="M6 18L18 6M6 6l12 12" />
					</svg>
				</button>
			</div>

			<form onsubmit={(e) => { e.preventDefault(); handleSubmit(); }} class="space-y-4">
				<div>
					<label for="fork-step" class="mb-1 block text-sm font-medium text-gray-700 dark:text-gray-300">
						Start from step
					</label>
					<select
						id="fork-step"
						bind:value={selectedStep}
						class="w-full rounded-md border border-gray-300 bg-white px-3 py-2 text-sm text-gray-900 focus:border-violet-500 focus:outline-none dark:border-gray-600 dark:bg-gray-700 dark:text-gray-100"
					>
						<option value={0}>Beginning (full retry)</option>
						{#each steps as step, i}
							<option value={i + 1}>
								Step {i + 1}: {step.functionName} ({step.status === 'SUCCESS' ? 'completed' : step.status === 'ERROR' ? 'failed' : step.status.toLowerCase()})
							</option>
						{/each}
					</select>
					<p class="mt-1 text-xs text-gray-500 dark:text-gray-400">
						Re-execute from this step onwards. Prior completed steps will be replayed from checkpoint.
					</p>
				</div>

				<div>
					<label for="fork-id" class="mb-1 block text-sm font-medium text-gray-700 dark:text-gray-300">
						New workflow ID <span class="font-normal text-gray-400">(optional)</span>
					</label>
					<input
						id="fork-id"
						type="text"
						bind:value={newWorkflowId}
						placeholder="Leave blank to auto-generate"
						class="w-full rounded-md border border-gray-300 bg-white px-3 py-2 text-sm text-gray-900 placeholder-gray-400 focus:border-violet-500 focus:outline-none dark:border-gray-600 dark:bg-gray-700 dark:text-gray-100"
					/>
				</div>

				{#if submitError}
					<div class="rounded-md bg-red-50 p-3 text-sm text-red-700 dark:bg-red-900/20 dark:text-red-400">
						{submitError}
					</div>
				{/if}

				<div class="flex justify-end gap-3 pt-2">
					<button
						type="button"
						onclick={onclose}
						disabled={submitting}
						class="rounded-md border border-gray-300 px-4 py-2 text-sm font-medium text-gray-700 hover:bg-gray-50 disabled:opacity-40 dark:border-gray-600 dark:text-gray-300 dark:hover:bg-gray-700"
					>
						Cancel
					</button>
					<button
						type="submit"
						disabled={submitting}
						class="rounded-md bg-violet-600 px-4 py-2 text-sm font-medium text-white hover:bg-violet-700 disabled:opacity-40 dark:bg-violet-500 dark:hover:bg-violet-600"
					>
						{submitting ? 'Forking...' : 'Fork'}
					</button>
				</div>
			</form>
		</div>
	</div>
{/if}
