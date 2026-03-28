<script lang="ts">
	import type { Snippet } from 'svelte';
	import { fade, fly } from 'svelte/transition';
	import type { ToastType } from '$types/common';

	interface Props {
		type?: ToastType;
		message?: string;
		dismissible?: boolean;
		ondismiss?: () => void;
		children?: Snippet;
	}

	const {
		type = 'info',
		message = '',
		dismissible = true,
		ondismiss,
		children
	}: Props = $props();

	const typeConfig: Record<ToastType, { icon: string; bgColor: string; textColor: string; iconColor: string }> = {
		success: {
			icon: 'M9 12l2 2 4-4m6 2a9 9 0 11-18 0 9 9 0 0118 0z',
			bgColor: 'bg-green-50 dark:bg-green-900/20',
			textColor: 'text-green-800 dark:text-green-200',
			iconColor: 'text-green-500 dark:text-green-400'
		},
		error: {
			icon: 'M10 14l2-2m0 0l2-2m-2 2l-2-2m2 2l2 2m7-2a9 9 0 11-18 0 9 9 0 0118 0z',
			bgColor: 'bg-red-50 dark:bg-red-900/20',
			textColor: 'text-red-800 dark:text-red-200',
			iconColor: 'text-red-500 dark:text-red-400'
		},
		warning: {
			icon: 'M12 9v2m0 4h.01m-6.938 4h13.856c1.54 0 2.502-1.667 1.732-3L13.732 4c-.77-1.333-2.694-1.333-3.464 0L3.34 16c-.77 1.333.192 3 1.732 3z',
			bgColor: 'bg-yellow-50 dark:bg-yellow-900/20',
			textColor: 'text-yellow-800 dark:text-yellow-200',
			iconColor: 'text-yellow-500 dark:text-yellow-400'
		},
		info: {
			icon: 'M13 16h-1v-4h-1m1-4h.01M21 12a9 9 0 11-18 0 9 9 0 0118 0z',
			bgColor: 'bg-violet-50 dark:bg-violet-900/20',
			textColor: 'text-violet-800 dark:text-violet-200',
			iconColor: 'text-violet-500 dark:text-violet-400'
		}
	};

	const config = $derived(typeConfig[type]);
</script>

<div
	class="pointer-events-auto w-full max-w-sm overflow-hidden rounded-lg shadow-lg ring-1 ring-black/5 {config.bgColor}"
	role="alert"
	transition:fly={{ x: 100, duration: 200 }}
>
	<div class="p-4">
		<div class="flex items-start">
			<div class="flex-shrink-0">
				<svg
					class="h-5 w-5 {config.iconColor}"
					xmlns="http://www.w3.org/2000/svg"
					fill="none"
					viewBox="0 0 24 24"
					stroke="currentColor"
					stroke-width="2"
				>
					<path stroke-linecap="round" stroke-linejoin="round" d={config.icon} />
				</svg>
			</div>
			<div class="ml-3 w-0 flex-1">
				{#if children}
					{@render children()}
				{:else}
					<p class="text-sm font-medium {config.textColor}">{message}</p>
				{/if}
			</div>
			{#if dismissible}
				<div class="ml-4 flex flex-shrink-0">
					<button
						type="button"
						class="inline-flex rounded-md {config.bgColor} {config.textColor} hover:opacity-75 focus:outline-none focus:ring-2 focus:ring-violet-500 focus:ring-offset-2"
						onclick={ondismiss}
					>
						<span class="sr-only">Close</span>
						<svg class="h-5 w-5" viewBox="0 0 20 20" fill="currentColor">
							<path
								fill-rule="evenodd"
								d="M4.293 4.293a1 1 0 011.414 0L10 8.586l4.293-4.293a1 1 0 111.414 1.414L11.414 10l4.293 4.293a1 1 0 01-1.414 1.414L10 11.414l-4.293 4.293a1 1 0 01-1.414-1.414L8.586 10 4.293 5.707a1 1 0 010-1.414z"
								clip-rule="evenodd"
							/>
						</svg>
					</button>
				</div>
			{/if}
		</div>
	</div>
</div>