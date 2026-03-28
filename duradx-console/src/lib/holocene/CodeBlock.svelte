<script lang="ts">
	import CopyButton from '$holocene/CopyButton.svelte';

	interface Props {
		content: unknown;
		language?: string;
		maxHeight?: number;
	}

	const { content, language = 'json', maxHeight }: Props = $props();

	const formatted = $derived(() => {
		if (content === null || content === undefined) return '';
		if (typeof content === 'string') {
			// Try to parse and re-format if it looks like JSON
			try {
				const parsed = JSON.parse(content);
				return JSON.stringify(parsed, null, 2);
			} catch {
				return content;
			}
		}
		try {
			return JSON.stringify(content, null, 2);
		} catch {
			return String(content);
		}
	});

	const lines = $derived(() => formatted().split('\n'));
	const showLineNumbers = $derived(() => lines().length > 10);

	const maxHeightStyle = $derived(() =>
		maxHeight ? `max-height: ${maxHeight}px;` : ''
	);
</script>

<div class="relative rounded-lg border border-gray-200 bg-gray-50 dark:border-gray-700 dark:bg-gray-900">
	<div class="absolute right-2 top-2 z-10">
		<CopyButton text={formatted()} label="Copy code" />
	</div>

	<div
		class="overflow-auto {showLineNumbers() ? 'pl-10' : 'pl-4'} py-4 pr-10"
		style={maxHeightStyle()}
	>
		{#if showLineNumbers()}
			<div class="pointer-events-none absolute left-0 top-0 flex flex-col py-4 pl-2 pr-2 text-right">
				{#each lines() as _, i}
					<span class="font-mono text-xs leading-5 text-gray-400 dark:text-gray-600 select-none">
						{i + 1}
					</span>
				{/each}
			</div>
		{/if}

		<pre
			data-language={language}
			class="whitespace-pre font-mono text-xs leading-5 text-gray-800 dark:text-gray-200"
		>{formatted()}</pre>
	</div>
</div>
