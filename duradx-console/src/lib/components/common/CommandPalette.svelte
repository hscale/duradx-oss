<script lang="ts">
	import { goto } from '$app/navigation';
	import { workflowService } from '$services/workflow';
	import type { Workflow } from '$types/workflow';

	interface Props {
		open: boolean;
		onclose: () => void;
	}

	const { open, onclose }: Props = $props();

	let query = $state('');
	let results = $state<Workflow[]>([]);
	let selectedIndex = $state(0);
	let searching = $state(false);
	let debounceTimer: ReturnType<typeof setTimeout> | null = null;

	$effect(() => {
		if (open) {
			query = '';
			results = [];
			selectedIndex = 0;
		}
	});

	$effect(() => {
		if (!query.trim()) {
			results = [];
			return;
		}
		if (debounceTimer) clearTimeout(debounceTimer);
		debounceTimer = setTimeout(() => {
			doSearch(query);
		}, 300);
		return () => {
			if (debounceTimer) clearTimeout(debounceTimer);
		};
	});

	async function doSearch(q: string): Promise<void> {
		searching = true;
		try {
			const found = await workflowService.list({ workflow_name: q, limit: 8, sort_desc: true });
			results = found;
			selectedIndex = 0;
		} catch {
			results = [];
		} finally {
			searching = false;
		}
	}

	function handleKeydown(e: KeyboardEvent): void {
		if (!open) return;
		if (e.key === 'Escape') {
			onclose();
			return;
		}
		if (e.key === 'ArrowDown') {
			e.preventDefault();
			selectedIndex = Math.min(selectedIndex + 1, results.length - 1);
		} else if (e.key === 'ArrowUp') {
			e.preventDefault();
			selectedIndex = Math.max(selectedIndex - 1, 0);
		} else if (e.key === 'Enter' && results[selectedIndex]) {
			navigate(results[selectedIndex]);
		}
	}

	function navigate(workflow: Workflow): void {
		onclose();
		goto(`/workflows/${workflow.workflowId}`);
	}
</script>

<svelte:window onkeydown={handleKeydown} />

{#if open}
	<div
		class="fixed inset-0 z-50 flex items-start justify-center pt-20 px-4"
		role="presentation"
		onclick={onclose}
	>
		<div class="absolute inset-0 bg-black/40"></div>
		<div
			class="relative w-full max-w-lg overflow-hidden rounded-xl bg-white shadow-2xl dark:bg-gray-800"
			role="dialog"
			aria-modal="true"
			aria-label="Command palette"
			onclick={(e) => e.stopPropagation()}
		>
			<!-- Search input -->
			<div class="flex items-center border-b border-gray-200 px-4 dark:border-gray-700">
				<svg class="h-5 w-5 flex-shrink-0 text-gray-400" xmlns="http://www.w3.org/2000/svg" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2">
					<path stroke-linecap="round" stroke-linejoin="round" d="M21 21l-6-6m2-5a7 7 0 11-14 0 7 7 0 0114 0z" />
				</svg>
				<input
					type="text"
					bind:value={query}
					placeholder="Search workflows..."
					class="w-full bg-transparent px-3 py-4 text-sm text-gray-900 placeholder-gray-400 focus:outline-none dark:text-gray-100"
					autofocus
				/>
				{#if searching}
					<svg class="h-4 w-4 animate-spin text-gray-400" xmlns="http://www.w3.org/2000/svg" fill="none" viewBox="0 0 24 24">
						<circle class="opacity-25" cx="12" cy="12" r="10" stroke="currentColor" stroke-width="4"></circle>
						<path class="opacity-75" fill="currentColor" d="M4 12a8 8 0 018-8v8z"></path>
					</svg>
				{/if}
			</div>

			<!-- Results -->
			{#if results.length > 0}
				<ul class="max-h-72 overflow-y-auto py-2">
					{#each results as workflow, i}
						<li>
							<button
								type="button"
								class="w-full px-4 py-2.5 text-left transition-colors {selectedIndex === i ? 'bg-violet-50 dark:bg-violet-900/30' : 'hover:bg-gray-50 dark:hover:bg-gray-700/50'}"
								onmouseenter={() => (selectedIndex = i)}
								onclick={() => navigate(workflow)}
							>
								<div class="flex items-center justify-between gap-3">
									<div class="min-w-0">
										<p class="truncate text-sm font-medium text-gray-900 dark:text-gray-100">
											{workflow.workflowName || workflow.workflowId}
										</p>
										<p class="truncate font-mono text-xs text-gray-400 dark:text-gray-500">
											{workflow.workflowId.slice(0, 20)}...
										</p>
									</div>
									<span class="shrink-0 rounded-full px-2 py-0.5 text-xs font-medium {
										workflow.status === 'RUNNING' ? 'bg-violet-100 text-violet-700 dark:bg-violet-900 dark:text-violet-300' :
										workflow.status === 'SUCCESS' ? 'bg-green-100 text-green-700 dark:bg-green-900 dark:text-green-300' :
										workflow.status === 'ERROR' ? 'bg-red-100 text-red-700 dark:bg-red-900 dark:text-red-300' :
										'bg-gray-100 text-gray-700 dark:bg-gray-700 dark:text-gray-300'
									}">
										{workflow.status}
									</span>
								</div>
							</button>
						</li>
					{/each}
				</ul>
			{:else if query.trim() && !searching}
				<div class="py-8 text-center text-sm text-gray-400 dark:text-gray-500">No workflows found</div>
			{:else if !query.trim()}
				<div class="py-8 text-center text-sm text-gray-400 dark:text-gray-500">
					Type to search workflows&nbsp;&nbsp;<kbd class="rounded bg-gray-100 px-1.5 py-0.5 text-xs font-mono dark:bg-gray-700">Esc</kbd> to close
				</div>
			{/if}
		</div>
	</div>
{/if}
