<script lang="ts">
	import Card from '$holocene/Card.svelte';
	import { adminService } from '$services/admin';

	let cutoffDatetime = $state('');
	let confirmed = $state(false);
	let submitting = $state(false);
	let done = $state(false);
	let error = $state<string | null>(null);

	async function handleSubmit(): Promise<void> {
		if (!cutoffDatetime || !confirmed) return;
		submitting = true;
		error = null;
		done = false;
		try {
			const cutoffMs = new Date(cutoffDatetime).getTime();
			await adminService.globalTimeout(cutoffMs);
			done = true;
		} catch (e) {
			error = e instanceof Error ? e.message : 'Global timeout failed';
		} finally {
			submitting = false;
		}
	}
</script>

<Card>
	{#snippet header()}
		<h2 class="text-base font-semibold text-gray-900 dark:text-white">Global Timeout</h2>
	{/snippet}

	<p class="mb-4 text-sm text-gray-500 dark:text-gray-400">
		Cancel all workflows that started before the specified cutoff time.
	</p>

	<form onsubmit={(e) => { e.preventDefault(); handleSubmit(); }} class="space-y-4">
		<div>
			<label for="cutoff-dt" class="mb-1 block text-sm font-medium text-gray-700 dark:text-gray-300">
				Cutoff datetime
			</label>
			<input
				id="cutoff-dt"
				type="datetime-local"
				bind:value={cutoffDatetime}
				class="w-full rounded-md border border-gray-300 bg-white px-3 py-2 text-sm text-gray-900 focus:border-violet-500 focus:outline-none dark:border-gray-600 dark:bg-gray-700 dark:text-gray-100"
			/>
		</div>

		<label class="flex items-center gap-2 text-sm text-gray-700 dark:text-gray-300">
			<input type="checkbox" bind:checked={confirmed} class="h-4 w-4 rounded border-gray-300" />
			I understand this will cancel all workflows before the cutoff
		</label>

		{#if error}
			<div class="rounded-md bg-red-50 p-3 text-sm text-red-700 dark:bg-red-900/20 dark:text-red-400">{error}</div>
		{/if}
		{#if done}
			<div class="rounded-md bg-green-50 p-3 text-sm text-green-800 dark:bg-green-900/20 dark:text-green-300">Global timeout applied.</div>
		{/if}

		<button
			type="submit"
			disabled={submitting || !cutoffDatetime || !confirmed}
			class="rounded-md bg-red-600 px-4 py-2 text-sm font-medium text-white hover:bg-red-700 disabled:opacity-40"
		>
			{submitting ? 'Cancelling...' : 'Cancel All Before Cutoff'}
		</button>
	</form>
</Card>
