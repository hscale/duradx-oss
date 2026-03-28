<script lang="ts">
	import Card from '$holocene/Card.svelte';
	import { adminService } from '$services/admin';

	let executorId = $state('local');
	let submitting = $state(false);
	let recovered = $state<string[]>([]);
	let error = $state<string | null>(null);

	async function handleSubmit(): Promise<void> {
		submitting = true;
		error = null;
		recovered = [];
		try {
			const ids = executorId.trim() ? [executorId.trim()] : [];
			recovered = await adminService.triggerRecovery(ids);
		} catch (e) {
			error = e instanceof Error ? e.message : 'Recovery failed';
		} finally {
			submitting = false;
		}
	}
</script>

<Card>
	{#snippet header()}
		<h2 class="text-base font-semibold text-gray-900 dark:text-white">Workflow Recovery</h2>
	{/snippet}

	<p class="mb-4 text-sm text-gray-500 dark:text-gray-400">
		Trigger recovery for PENDING workflows assigned to a specific executor. Leave blank to recover all.
	</p>

	<form onsubmit={(e) => { e.preventDefault(); handleSubmit(); }} class="space-y-4">
		<div>
			<label for="executor-id" class="mb-1 block text-sm font-medium text-gray-700 dark:text-gray-300">
				Executor ID
			</label>
			<input
				id="executor-id"
				type="text"
				bind:value={executorId}
				placeholder="local"
				class="w-full rounded-md border border-gray-300 bg-white px-3 py-2 text-sm text-gray-900 focus:border-violet-500 focus:outline-none dark:border-gray-600 dark:bg-gray-700 dark:text-gray-100"
			/>
		</div>

		{#if error}
			<div class="rounded-md bg-red-50 p-3 text-sm text-red-700 dark:bg-red-900/20 dark:text-red-400">{error}</div>
		{/if}

		{#if recovered.length > 0}
			<div class="rounded-md bg-green-50 p-3 dark:bg-green-900/20">
				<p class="mb-2 text-sm font-medium text-green-800 dark:text-green-300">
					Recovered {recovered.length} workflow(s):
				</p>
				<ul class="space-y-1">
					{#each recovered as id}
						<li>
							<a href="/workflows/{id}" class="font-mono text-xs text-violet-600 hover:underline dark:text-violet-400">{id}</a>
						</li>
					{/each}
				</ul>
			</div>
		{/if}

		<button
			type="submit"
			disabled={submitting}
			class="rounded-md bg-violet-600 px-4 py-2 text-sm font-medium text-white hover:bg-violet-700 disabled:opacity-40"
		>
			{submitting ? 'Recovering...' : 'Trigger Recovery'}
		</button>
	</form>
</Card>
