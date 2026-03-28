<script lang="ts">
	import type { Snippet } from 'svelte';
	import { fade, scale } from 'svelte/transition';

	type ModalSize = 'sm' | 'md' | 'lg' | 'xl' | 'full';

	interface Props {
		open?: boolean;
		size?: ModalSize;
		closeOnBackdrop?: boolean;
		closeOnEscape?: boolean;
		title?: string;
		header?: Snippet;
		footer?: Snippet;
		children?: Snippet;
		onclose?: () => void;
	}

	const {
		open = $bindable(false),
		size = 'md',
		closeOnBackdrop = true,
		closeOnEscape = true,
		title = '',
		header,
		footer,
		children,
		onclose
	}: Props = $props();

	const sizeClasses: Record<ModalSize, string> = {
		sm: 'max-w-sm',
		md: 'max-w-md',
		lg: 'max-w-lg',
		xl: 'max-w-xl',
		full: 'max-w-4xl'
	};

	function close(): void {
		onclose?.();
	}

	function handleBackdropClick(event: MouseEvent): void {
		if (closeOnBackdrop && event.target === event.currentTarget) {
			close();
		}
	}

	function handleKeydown(event: KeyboardEvent): void {
		if (closeOnEscape && event.key === 'Escape') {
			close();
		}
	}
</script>

<svelte:window onkeydown={handleKeydown} />

{#if open}
	<div
		class="fixed inset-0 z-50 flex items-center justify-center overflow-y-auto"
		role="dialog"
		aria-modal="true"
		aria-labelledby={title ? 'modal-title' : undefined}
	>
		<!-- Backdrop -->
		<div
			class="fixed inset-0 bg-black/50 dark:bg-black/70"
			transition:fade={{ duration: 150 }}
			onclick={handleBackdropClick}
			onkeydown={(e) => e.key === 'Enter' && handleBackdropClick(e as unknown as MouseEvent)}
			role="button"
			tabindex="-1"
		></div>

		<!-- Modal Panel -->
		<div
			class="relative z-10 mx-4 w-full rounded-lg bg-white shadow-xl dark:bg-gray-800 {sizeClasses[size]}"
			transition:scale={{ duration: 150, start: 0.95 }}
		>
			<!-- Header -->
			{#if header || title}
				<div
					class="flex items-center justify-between border-b border-gray-200 px-4 py-3 dark:border-gray-700"
				>
					{#if header}
						{@render header()}
					{:else if title}
						<h2
							id="modal-title"
							class="text-lg font-semibold text-gray-900 dark:text-gray-100"
						>
							{title}
						</h2>
					{/if}

					<button
						type="button"
						class="rounded-md p-1 text-gray-400 hover:bg-gray-100 hover:text-gray-500 focus:outline-none focus:ring-2 focus:ring-violet-500 dark:hover:bg-gray-700 dark:hover:text-gray-300"
						onclick={close}
						aria-label="Close modal"
					>
						<svg
							class="h-5 w-5"
							xmlns="http://www.w3.org/2000/svg"
							fill="none"
							viewBox="0 0 24 24"
							stroke="currentColor"
							stroke-width="2"
						>
							<path stroke-linecap="round" stroke-linejoin="round" d="M6 18L18 6M6 6l12 12" />
						</svg>
					</button>
				</div>
			{/if}

			<!-- Body -->
			{#if children}
				<div class="p-4">
					{@render children()}
				</div>
			{/if}

			<!-- Footer -->
			{#if footer}
				<div
					class="flex items-center justify-end gap-2 border-t border-gray-200 px-4 py-3 dark:border-gray-700"
				>
					{@render footer()}
				</div>
			{/if}
		</div>
	</div>
{/if}