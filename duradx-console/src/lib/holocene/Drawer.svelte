<script lang="ts">
	import type { Snippet } from 'svelte';
	import { fade, fly } from 'svelte/transition';

	interface Props {
		open: boolean;
		title: string;
		width?: string;
		onclose?: () => void;
		children?: Snippet;
	}

	const { open, title, width = 'max-w-lg', onclose, children }: Props = $props();

	function handleKeydown(e: KeyboardEvent): void {
		if (e.key === 'Escape') onclose?.();
	}
</script>

<svelte:window onkeydown={handleKeydown} />

{#if open}
	<!-- Backdrop -->
	<div
		class="fixed inset-0 z-40 bg-black/40"
		role="presentation"
		transition:fade={{ duration: 200 }}
		onclick={onclose}
	></div>

	<!-- Panel -->
	<div
		class="fixed right-0 top-0 z-50 flex h-full w-full flex-col bg-white shadow-xl dark:bg-gray-800 {width}"
		role="dialog"
		aria-modal="true"
		aria-label={title}
		transition:fly={{ x: 400, duration: 300 }}
	>
		<!-- Header -->
		<div class="flex items-center justify-between border-b border-gray-200 px-6 py-4 dark:border-gray-700">
			<h2 class="text-lg font-semibold text-gray-900 dark:text-white">{title}</h2>
			<button
				type="button"
				onclick={onclose}
				class="rounded-md p-1.5 text-gray-400 hover:bg-gray-100 hover:text-gray-600 dark:hover:bg-gray-700 dark:hover:text-gray-300"
				aria-label="Close"
			>
				<svg class="h-5 w-5" xmlns="http://www.w3.org/2000/svg" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2">
					<path stroke-linecap="round" stroke-linejoin="round" d="M6 18L18 6M6 6l12 12" />
				</svg>
			</button>
		</div>

		<!-- Body -->
		<div class="flex-1 overflow-y-auto px-6 py-4">
			{#if children}
				{@render children()}
			{/if}
		</div>
	</div>
{/if}
