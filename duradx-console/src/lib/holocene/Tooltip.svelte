<script lang="ts">
	import type { Snippet } from 'svelte';

	interface Props {
		text: string;
		position?: 'top' | 'bottom';
		delay?: number;
		children: Snippet;
	}

	const { text, position = 'top', delay = 200, children }: Props = $props();

	let open = $state(false);
	let wrapperEl: HTMLSpanElement | undefined;
	let tooltipEl: HTMLDivElement | undefined;
	let openTimer: ReturnType<typeof setTimeout> | null = null;

	function show(): void {
		openTimer = setTimeout(() => { open = true; }, delay);
	}

	function hide(): void {
		if (openTimer) {
			clearTimeout(openTimer);
			openTimer = null;
		}
		open = false;
	}

	const positionClasses = $derived(
		position === 'top'
			? 'bottom-full left-1/2 -translate-x-1/2 mb-1.5'
			: 'top-full left-1/2 -translate-x-1/2 mt-1.5'
	);
</script>

<span
	bind:this={wrapperEl}
	class="relative inline-flex"
	onmouseenter={show}
	onmouseleave={hide}
	onfocus={show}
	onblur={hide}
>
	{@render children()}

	{#if open && text}
		<div
			bind:this={tooltipEl}
			role="tooltip"
			class="pointer-events-none absolute z-50 whitespace-nowrap rounded bg-gray-900 px-2 py-1 text-xs font-medium text-white shadow-lg dark:bg-gray-700 {positionClasses}"
		>
			{text}
			<span
				class="absolute left-1/2 -translate-x-1/2 border-4 border-transparent {position === 'top'
					? 'top-full border-t-gray-900 dark:border-t-gray-700'
					: 'bottom-full border-b-gray-900 dark:border-b-gray-700'}"
			></span>
		</div>
	{/if}
</span>
