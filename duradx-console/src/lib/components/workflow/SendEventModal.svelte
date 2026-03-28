<script lang="ts">
	import Modal from '$holocene/Modal.svelte';
	import { api } from '$api/client';

	interface Props {
		workflowId: string;
		open: boolean;
		onclose: () => void;
		onsuccess?: () => void;
	}

	const { workflowId, open, onclose, onsuccess }: Props = $props();

	let eventKey = $state('');
	let payload = $state('');
	let submitting = $state(false);
	let error = $state<string | null>(null);
	let payloadError = $state<string | null>(null);

	function validatePayload(): boolean {
		if (!payload.trim()) return true;
		try {
			JSON.parse(payload.trim());
			payloadError = null;
			return true;
		} catch {
			payloadError = 'Payload must be valid JSON';
			return false;
		}
	}

	async function handleSubmit(): Promise<void> {
		if (!eventKey.trim()) {
			error = 'Event key is required';
			return;
		}
		if (!validatePayload()) return;

		submitting = true;
		error = null;
		try {
			const body: Record<string, unknown> = { key: eventKey.trim() };
			if (payload.trim()) body.payload = JSON.parse(payload.trim());
			await api.post(`/workflows/${encodeURIComponent(workflowId)}/send`, body);
			onsuccess?.();
			onclose();
		} catch (e) {
			if (e instanceof Error && e.message.includes('404')) {
				error = 'Feature not available on this DuraDX version.';
			} else {
				error = e instanceof Error ? e.message : 'Failed to send event';
			}
		} finally {
			submitting = false;
		}
	}

	function handleClose(): void {
		eventKey = '';
		payload = '';
		error = null;
		payloadError = null;
		onclose();
	}
</script>

<Modal {open} title="Send Event" onclose={handleClose}>
	{#snippet children()}
		<form onsubmit={(e) => { e.preventDefault(); handleSubmit(); }} class="space-y-4">
			<div>
				<label for="event-key" class="mb-1 block text-sm font-medium text-gray-700 dark:text-gray-300">
					Event Key
				</label>
				<input
					id="event-key"
					type="text"
					bind:value={eventKey}
					placeholder="e.g. payment.received"
					class="w-full rounded-md border border-gray-300 bg-white px-3 py-2 text-sm text-gray-900 focus:border-violet-500 focus:outline-none dark:border-gray-600 dark:bg-gray-700 dark:text-gray-100"
				/>
			</div>

			<div>
				<label for="event-payload" class="mb-1 block text-sm font-medium text-gray-700 dark:text-gray-300">
					Payload <span class="font-normal text-gray-400">(optional, JSON)</span>
				</label>
				<textarea
					id="event-payload"
					bind:value={payload}
					rows="5"
					placeholder="{'{"} &quot;key&quot;: &quot;value&quot; {'}'}"
					class="w-full rounded-md border border-gray-300 bg-white px-3 py-2 font-mono text-sm text-gray-900 focus:border-violet-500 focus:outline-none dark:border-gray-600 dark:bg-gray-700 dark:text-gray-100"
					class:border-red-400={!!payloadError}
					onblur={validatePayload}
				></textarea>
				{#if payloadError}
					<p class="mt-1 text-xs text-red-500">{payloadError}</p>
				{/if}
			</div>

			{#if error}
				<div class="rounded-md bg-red-50 p-3 text-sm text-red-700 dark:bg-red-900/20 dark:text-red-400">{error}</div>
			{/if}

			<div class="flex justify-end gap-3">
				<button type="button" onclick={handleClose} class="rounded-md border border-gray-300 px-4 py-2 text-sm font-medium text-gray-700 hover:bg-gray-50 dark:border-gray-600 dark:text-gray-300 dark:hover:bg-gray-700">
					Cancel
				</button>
				<button
					type="submit"
					disabled={submitting}
					class="rounded-md bg-violet-600 px-4 py-2 text-sm font-medium text-white hover:bg-violet-700 disabled:opacity-40"
				>
					{submitting ? 'Sending...' : 'Send Event'}
				</button>
			</div>
		</form>
	{/snippet}
</Modal>
