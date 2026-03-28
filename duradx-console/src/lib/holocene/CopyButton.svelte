<script lang="ts">
	interface Props {
		text: string;
		label?: string;
		size?: 'sm' | 'md';
		class?: string;
	}

	const { text, label = 'Copy', size = 'md', class: extraClass = '' }: Props = $props();

	let copied = $state(false);
	let timer: ReturnType<typeof setTimeout> | null = null;

	async function handleCopy(): Promise<void> {
		try {
			await navigator.clipboard.writeText(text);
			copied = true;
			if (timer) clearTimeout(timer);
			timer = setTimeout(() => {
				copied = false;
				timer = null;
			}, 2000);
		} catch {
			// clipboard unavailable; silently fail
		}
	}
</script>

<button
	type="button"
	onclick={handleCopy}
	aria-label={copied ? 'Copied' : label}
	title={copied ? 'Copied!' : label}
	class="inline-flex items-center justify-center rounded text-gray-400 transition-colors hover:text-gray-600 dark:hover:text-gray-300 {size === 'sm' ? 'p-0.5' : 'p-1'} {extraClass}"
>
	{#if copied}
		<!-- Checkmark -->
		<svg class="{size === 'sm' ? 'h-3.5 w-3.5' : 'h-4 w-4'} text-green-500" xmlns="http://www.w3.org/2000/svg" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2.5">
			<path stroke-linecap="round" stroke-linejoin="round" d="M5 13l4 4L19 7" />
		</svg>
	{:else}
		<!-- Copy icon -->
		<svg class="{size === 'sm' ? 'h-3.5 w-3.5' : 'h-4 w-4'}" xmlns="http://www.w3.org/2000/svg" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2">
			<path stroke-linecap="round" stroke-linejoin="round" d="M8 16H6a2 2 0 01-2-2V6a2 2 0 012-2h8a2 2 0 012 2v2m-6 12h8a2 2 0 002-2v-8a2 2 0 00-2-2h-8a2 2 0 00-2 2v8a2 2 0 002 2z" />
		</svg>
	{/if}
</button>
