<script lang="ts">
	import Card from '$holocene/Card.svelte';
	import { adminService } from '$services/admin';

	let submitting = $state(false);
	let done = $state(false);
	let error = $state<string | null>(null);

	async function handleDeactivate(): Promise<void> {
		if (!confirm('Are you sure you want to deactivate this executor? It will stop processing workflows.')) {
			return;
		}
		submitting = true;
		error = null;
		done = false;
		try {
			await adminService.deactivate();
			done = true;
		} catch (e) {
			error = e instanceof Error ? e.message : 'Deactivation failed';
		} finally {
			submitting = false;
		}
	}
</script>

<Card>
	{#snippet header()}
		<h2 class="text-base font-semibold text-gray-900 dark:text-white">Deactivate Executor</h2>
	{/snippet}

	<p class="mb-4 text-sm text-gray-500 dark:text-gray-400">
		Deactivate the current executor. It will stop picking up new workflows and drain gracefully.
	</p>

	{#if error}
		<div class="mb-4 rounded-md bg-red-50 p-3 text-sm text-red-700 dark:bg-red-900/20 dark:text-red-400">{error}</div>
	{/if}
	{#if done}
		<div class="mb-4 rounded-md bg-green-50 p-3 text-sm text-green-800 dark:bg-green-900/20 dark:text-green-300">Executor deactivated successfully.</div>
	{/if}

	<button
		type="button"
		disabled={submitting}
		onclick={handleDeactivate}
		class="rounded-md bg-red-600 px-4 py-2 text-sm font-medium text-white hover:bg-red-700 disabled:opacity-40"
	>
		{submitting ? 'Deactivating...' : 'Deactivate Executor'}
	</button>
</Card>
