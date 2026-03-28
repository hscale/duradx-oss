<script lang="ts">
	import { workflowService } from '$services/workflow';
	import type { InlineRunStatus } from '$services/workflow';

	interface Props {
		open: boolean;
		onclose: () => void;
		onsuccess: (workflowId: string) => void;
	}

	const { open, onclose, onsuccess }: Props = $props();

	let yamlInput = $state('');
	let jsonInput = $state('');
	let queueName = $state('');
	let submitting = $state(false);
	let submitError = $state<string | null>(null);
	let runResult = $state<{ workflow_id: string; status: string } | null>(null);
	let pollStatus = $state<InlineRunStatus | null>(null);
	let pollTimer: ReturnType<typeof setTimeout> | null = null;

	const exampleYaml = `name: hello-world
steps:
  - id: greet
    type: http
    config:
      method: GET
      url: https://httpbin.org/get`;

	$effect(() => {
		if (open) {
			yamlInput = '';
			jsonInput = '';
			queueName = '';
			submitError = null;
			runResult = null;
			pollStatus = null;
			if (pollTimer) clearTimeout(pollTimer);
		}
		return () => {
			if (pollTimer) clearTimeout(pollTimer);
		};
	});

	function parseDefinition(): unknown {
		const input = yamlInput.trim() || jsonInput.trim();
		if (!input) throw new Error('Please enter a workflow definition');

		// Try JSON first
		try {
			return JSON.parse(input);
		} catch {
			// Not JSON - for YAML we'd need a parser, so let's just send as-is
			// and let the backend handle it
		}

		throw new Error('Please enter a valid JSON workflow definition. YAML support requires the backend YAML parser.');
	}

	async function handleSubmit(): Promise<void> {
		submitting = true;
		submitError = null;
		try {
			const definition = parseDefinition();
			const result = await workflowService.runInline(
				definition,
				null,
				queueName.trim() || undefined
			);
			runResult = result;
			// Start polling status
			pollRunStatus(result.workflow_id);
		} catch (e) {
			submitError = e instanceof Error ? e.message : 'Failed to run workflow';
		} finally {
			submitting = false;
		}
	}

	async function pollRunStatus(workflowId: string): Promise<void> {
		try {
			const status = await workflowService.getInlineRunStatus(workflowId);
			pollStatus = status;
			if (status.status === 'RUNNING' || status.status === 'PENDING' || status.status === 'ENQUEUED') {
				pollTimer = setTimeout(() => pollRunStatus(workflowId), 2000);
			}
		} catch {
			// Silently stop polling on error
		}
	}

	function handleBackdropClick(): void {
		if (!submitting) onclose();
	}

	function handleKeydown(e: KeyboardEvent): void {
		if (e.key === 'Escape' && !submitting) onclose();
	}

	function handleViewWorkflow(): void {
		if (runResult) {
			onsuccess(runResult.workflow_id);
		}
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
			class="w-full max-w-2xl rounded-xl bg-white p-6 shadow-2xl dark:bg-gray-800"
			role="dialog"
			aria-modal="true"
			aria-label="Run workflow"
			onclick={(e) => e.stopPropagation()}
		>
			<div class="mb-4 flex items-center justify-between">
				<h2 class="text-lg font-semibold text-gray-900 dark:text-white">Run Inline Workflow</h2>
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

			{#if !runResult}
				<form onsubmit={(e) => { e.preventDefault(); handleSubmit(); }} class="space-y-4">
					<div>
						<label for="run-definition" class="mb-1 block text-sm font-medium text-gray-700 dark:text-gray-300">
							Workflow Definition (JSON)
						</label>
						<textarea
							id="run-definition"
							bind:value={yamlInput}
							placeholder={exampleYaml}
							rows={10}
							class="w-full rounded-md border border-gray-300 bg-white px-3 py-2 font-mono text-sm text-gray-900 placeholder-gray-400 focus:border-violet-500 focus:outline-none dark:border-gray-600 dark:bg-gray-700 dark:text-gray-100"
						></textarea>
					</div>

					<div>
						<label for="run-queue" class="mb-1 block text-sm font-medium text-gray-700 dark:text-gray-300">
							Queue Name <span class="font-normal text-gray-400">(optional)</span>
						</label>
						<input
							id="run-queue"
							type="text"
							bind:value={queueName}
							placeholder="Leave blank for default"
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
							{submitting ? 'Running...' : 'Run Workflow'}
						</button>
					</div>
				</form>
			{:else}
				<!-- Run result -->
				<div class="space-y-4">
					<div class="rounded-lg bg-green-50 p-4 dark:bg-green-900/20">
						<p class="text-sm font-medium text-green-800 dark:text-green-300">Workflow started successfully</p>
						<p class="mt-1 font-mono text-xs text-green-700 dark:text-green-400">{runResult.workflow_id}</p>
					</div>

					{#if pollStatus}
						<div class="rounded-lg border border-gray-200 p-4 dark:border-gray-700">
							<div class="flex items-center justify-between">
								<span class="text-sm font-medium text-gray-700 dark:text-gray-300">Status</span>
								<span class="rounded-full px-2 py-0.5 text-xs font-medium
									{pollStatus.status === 'SUCCESS' ? 'bg-green-100 text-green-800 dark:bg-green-900/30 dark:text-green-400' :
									 pollStatus.status === 'ERROR' ? 'bg-red-100 text-red-800 dark:bg-red-900/30 dark:text-red-400' :
									 'bg-blue-100 text-blue-800 dark:bg-blue-900/30 dark:text-blue-400'}">
									{pollStatus.status}
								</span>
							</div>
							{#if pollStatus.output}
								<div class="mt-3">
									<p class="text-xs font-medium text-gray-500 dark:text-gray-400">Output</p>
									<pre class="mt-1 max-h-40 overflow-auto rounded bg-gray-50 p-2 text-xs dark:bg-gray-900">{pollStatus.output}</pre>
								</div>
							{/if}
							{#if pollStatus.error}
								<div class="mt-3">
									<p class="text-xs font-medium text-red-500 dark:text-red-400">Error</p>
									<pre class="mt-1 max-h-40 overflow-auto rounded bg-red-50 p-2 text-xs text-red-700 dark:bg-red-900/20 dark:text-red-300">{pollStatus.error}</pre>
								</div>
							{/if}
							{#if pollStatus.status === 'RUNNING' || pollStatus.status === 'PENDING'}
								<div class="mt-2 flex items-center gap-2 text-xs text-gray-500">
									<span class="h-1.5 w-1.5 animate-pulse rounded-full bg-blue-500"></span>
									Polling...
								</div>
							{/if}
						</div>
					{/if}

					<div class="flex justify-end gap-3 pt-2">
						<button
							type="button"
							onclick={onclose}
							class="rounded-md border border-gray-300 px-4 py-2 text-sm font-medium text-gray-700 hover:bg-gray-50 dark:border-gray-600 dark:text-gray-300 dark:hover:bg-gray-700"
						>
							Close
						</button>
						<button
							type="button"
							onclick={handleViewWorkflow}
							class="rounded-md bg-violet-600 px-4 py-2 text-sm font-medium text-white hover:bg-violet-700 dark:bg-violet-500 dark:hover:bg-violet-600"
						>
							View Workflow
						</button>
					</div>
				</div>
			{/if}
		</div>
	</div>
{/if}
