<script lang="ts">
	import StatusBadge from '$components/common/StatusBadge.svelte';
	import Timestamp from '$components/common/Timestamp.svelte';
	import Button from '$holocene/Button.svelte';
	import type { WorkflowStatus } from '$api/types';

	interface Props {
		workflowId: string;
		workflowName: string;
		status: WorkflowStatus;
		createdAt: Date;
		updatedAt: Date;
		startedAt?: Date | null;
		canCancel?: boolean;
		canRetry?: boolean;
		canResume?: boolean;
		canSend?: boolean;
		oncancel?: () => void;
		onretry?: () => void;
		onresume?: () => void;
		onsend?: () => void;
	}

	const {
		workflowId,
		workflowName,
		status,
		createdAt,
		updatedAt,
		startedAt = null,
		canCancel = false,
		canRetry = false,
		canResume = false,
		canSend = false,
		oncancel,
		onretry,
		onresume,
		onsend
	}: Props = $props();

	let copied = $state(false);

	async function copyId(): Promise<void> {
		try {
			await navigator.clipboard.writeText(workflowId);
			copied = true;
			setTimeout(() => { copied = false; }, 2000);
		} catch (err) {
			console.error('Failed to copy:', err);
		}
	}
</script>

<div class="rounded-lg border border-gray-200 bg-white p-6 dark:border-gray-700 dark:bg-gray-800">
	<div class="flex flex-col gap-4 sm:flex-row sm:items-start sm:justify-between">
		<div class="min-w-0 flex-1">
			<div class="flex items-center gap-3">
				<h1 class="truncate text-2xl font-bold text-gray-900 dark:text-white">{workflowName}</h1>
				<StatusBadge {status} size="lg" />
			</div>

			<div class="mt-2 flex items-center gap-2">
				<span class="font-mono text-sm text-gray-500 dark:text-gray-400">{workflowId}</span>
				<button type="button" class="rounded p-1 text-gray-400 hover:bg-gray-100 hover:text-gray-600 dark:hover:bg-gray-700 dark:hover:text-gray-300" onclick={copyId} title="Copy workflow ID">
					{#if copied}
						<svg class="h-4 w-4 text-green-500" xmlns="http://www.w3.org/2000/svg" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2"><path stroke-linecap="round" stroke-linejoin="round" d="M5 13l4 4L19 7" /></svg>
					{:else}
						<svg class="h-4 w-4" xmlns="http://www.w3.org/2000/svg" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2"><path stroke-linecap="round" stroke-linejoin="round" d="M8 16H6a2 2 0 01-2-2V6a2 2 0 012-2h8a2 2 0 012 2v2m-6 12h8a2 2 0 002-2v-8a2 2 0 00-2-2h-8a2 2 0 00-2 2v8a2 2 0 002 2z" /></svg>
					{/if}
				</button>
			</div>

			<div class="mt-4 flex flex-wrap items-center gap-x-6 gap-y-2 text-sm text-gray-500 dark:text-gray-400">
				<div class="flex items-center gap-1.5">
					<span>Created:</span>
					<Timestamp date={createdAt} format="full" />
				</div>
				{#if startedAt}
					<div class="flex items-center gap-1.5">
						<span>Started:</span>
						<Timestamp date={startedAt} format="full" />
					</div>
				{/if}
				<div class="flex items-center gap-1.5">
					<span>Updated:</span>
					<Timestamp date={updatedAt} format="relative" />
				</div>
			</div>
		</div>

		<div class="flex shrink-0 gap-2">
			{#if canSend}
				<Button variant="secondary" size="sm" onclick={onsend}>Send Event</Button>
			{/if}
			{#if canResume}
				<Button variant="primary" size="sm" onclick={onresume}>Resume</Button>
			{/if}
			{#if canCancel}
				<Button variant="danger" size="sm" onclick={oncancel}>Cancel</Button>
			{/if}
			{#if canRetry}
				<Button variant="secondary" size="sm" onclick={onretry}>Retry</Button>
			{/if}
		</div>
	</div>
</div>
