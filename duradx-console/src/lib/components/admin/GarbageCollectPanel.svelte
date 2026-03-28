<script lang="ts">
	import Card from '$holocene/Card.svelte';
	import { adminService } from '$services/admin';

	let cutoffDatetime = $state('');
	let rowsThreshold = $state('');
	let submitting = $state(false);
	let done = $state(false);
	let error = $state<string | null>(null);

	async function handleSubmit(): Promise<void> {
		submitting = true;
		error = null;
		done = false;
		try {
			await adminService.garbageCollect({
				cutoff_epoch_timestamp_ms: cutoffDatetime ? new Date(cutoffDatetime).getTime() : undefined,
				rows_threshold: rowsThreshold ? parseInt(rowsThreshold, 10) : undefined
			});
			done = true;
		} catch (e) {
			error = e instanceof Error ? e.message : 'Garbage collection failed';
		} finally {
			submitting = false;
		}
	}
</script>

<Card>
	{#snippet header()}
		<h2 class="text-base font-semibold text-gray-900 dark:text-white">Garbage Collection</h2>
	{/snippet}

	<p class="mb-4 text-sm text-gray-500 dark:text-gray-400">
		Remove completed workflows from the database to free up space.
	</p>

	<form onsubmit={(e) => { e.preventDefault(); handleSubmit(); }} class="space-y-4">
		<div>
			<label for="gc-cutoff" class="mb-1 block text-sm font-medium text-gray-700 dark:text-gray-300">
				Cutoff datetime <span class="font-normal text-gray-400">(optional)</span>
			</label>
			<input
				id="gc-cutoff"
				type="datetime-local"
				bind:value={cutoffDatetime}
				class="w-full rounded-md border border-gray-300 bg-white px-3 py-2 text-sm text-gray-900 focus:border-violet-500 focus:outline-none dark:border-gray-600 dark:bg-gray-700 dark:text-gray-100"
			/>
		</div>

		<div>
			<label for="gc-rows" class="mb-1 block text-sm font-medium text-gray-700 dark:text-gray-300">
				Rows threshold <span class="font-normal text-gray-400">(optional)</span>
			</label>
			<input
				id="gc-rows"
				type="number"
				min="1"
				bind:value={rowsThreshold}
				placeholder="e.g. 10000"
				class="w-full rounded-md border border-gray-300 bg-white px-3 py-2 text-sm text-gray-900 focus:border-violet-500 focus:outline-none dark:border-gray-600 dark:bg-gray-700 dark:text-gray-100"
			/>
		</div>

		{#if error}
			<div class="rounded-md bg-red-50 p-3 text-sm text-red-700 dark:bg-red-900/20 dark:text-red-400">{error}</div>
		{/if}
		{#if done}
			<div class="rounded-md bg-green-50 p-3 text-sm text-green-800 dark:bg-green-900/20 dark:text-green-300">Garbage collection complete.</div>
		{/if}

		<button
			type="submit"
			disabled={submitting}
			class="rounded-md bg-orange-600 px-4 py-2 text-sm font-medium text-white hover:bg-orange-700 disabled:opacity-40"
		>
			{submitting ? 'Running GC...' : 'Run GC'}
		</button>
	</form>
</Card>
