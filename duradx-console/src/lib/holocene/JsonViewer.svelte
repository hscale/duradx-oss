<script lang="ts">
	interface Props {
		data: unknown;
		collapsed?: boolean;
		maxHeight?: string;
		showLineNumbers?: boolean;
		class?: string;
	}

	const {
		data,
		collapsed = false,
		maxHeight = '400px',
		showLineNumbers = true,
		class: className = ''
	}: Props = $props();

	let isCollapsed = $state(collapsed);
	let copied = $state(false);

	const formattedJson = $derived.by(() => {
		try {
			if (typeof data === 'string') {
				try {
					const parsed = JSON.parse(data);
					return JSON.stringify(parsed, null, 2);
				} catch {
					return data;
				}
			}
			return JSON.stringify(data, null, 2);
		} catch {
			return String(data);
		}
	});

	const lines = $derived(formattedJson.split('\n'));

	async function copyToClipboard(): Promise<void> {
		try {
			await navigator.clipboard.writeText(formattedJson);
			copied = true;
			setTimeout(() => {
				copied = false;
			}, 2000);
		} catch (err) {
			console.error('Failed to copy:', err);
		}
	}

	function toggleCollapse(): void {
		isCollapsed = !isCollapsed;
	}

	function highlightJson(text: string): string {
		return text
			.replace(
				/("(?:[^"\\]|\\.)*")\s*:/g,
				'<span class="text-violet-600 dark:text-violet-400">$1</span>:'
			)
			.replace(
				/:\s*("(?:[^"\\]|\\.)*")/g,
				': <span class="text-green-600 dark:text-green-400">$1</span>'
			)
			.replace(
				/:\s*(-?\d+\.?\d*)/g,
				': <span class="text-orange-600 dark:text-orange-400">$1</span>'
			)
			.replace(
				/:\s*(true|false)/g,
				': <span class="text-purple-600 dark:text-purple-400">$1</span>'
			)
			.replace(/:\s*(null)/g, ': <span class="text-gray-500 dark:text-gray-400">$1</span>');
	}
</script>

<div
	class="overflow-hidden rounded-lg border border-gray-200 bg-gray-50 dark:border-gray-700 dark:bg-gray-900 {className}"
>
	<div
		class="flex items-center justify-between border-b border-gray-200 bg-gray-100 px-3 py-2 dark:border-gray-700 dark:bg-gray-800"
	>
		<button
			type="button"
			class="flex items-center gap-1.5 text-xs font-medium text-gray-600 hover:text-gray-900 dark:text-gray-400 dark:hover:text-gray-200"
			onclick={toggleCollapse}
		>
			<svg
				class="h-3.5 w-3.5 transition-transform {isCollapsed ? '' : 'rotate-90'}"
				xmlns="http://www.w3.org/2000/svg"
				fill="none"
				viewBox="0 0 24 24"
				stroke="currentColor"
				stroke-width="2"
			>
				<path stroke-linecap="round" stroke-linejoin="round" d="M9 5l7 7-7 7" />
			</svg>
			{isCollapsed ? 'Expand' : 'Collapse'}
		</button>

		<button
			type="button"
			class="flex items-center gap-1.5 rounded px-2 py-1 text-xs font-medium text-gray-600 hover:bg-gray-200 hover:text-gray-900 dark:text-gray-400 dark:hover:bg-gray-700 dark:hover:text-gray-200"
			onclick={copyToClipboard}
		>
			{#if copied}
				<svg
					class="h-3.5 w-3.5 text-green-600 dark:text-green-400"
					xmlns="http://www.w3.org/2000/svg"
					fill="none"
					viewBox="0 0 24 24"
					stroke="currentColor"
					stroke-width="2"
				>
					<path stroke-linecap="round" stroke-linejoin="round" d="M5 13l4 4L19 7" />
				</svg>
				Copied!
			{:else}
				<svg
					class="h-3.5 w-3.5"
					xmlns="http://www.w3.org/2000/svg"
					fill="none"
					viewBox="0 0 24 24"
					stroke="currentColor"
					stroke-width="2"
				>
					<path
						stroke-linecap="round"
						stroke-linejoin="round"
						d="M8 16H6a2 2 0 01-2-2V6a2 2 0 012-2h8a2 2 0 012 2v2m-6 12h8a2 2 0 002-2v-8a2 2 0 00-2-2h-8a2 2 0 00-2 2v8a2 2 0 002 2z"
					/>
				</svg>
				Copy
			{/if}
		</button>
	</div>

	{#if !isCollapsed}
		<div class="overflow-auto p-3" style="max-height: {maxHeight};">
			<pre class="font-mono text-xs leading-relaxed"><code>{#each lines as line, i}<div class="flex">{#if showLineNumbers}<span class="mr-4 inline-block w-8 select-none text-right text-gray-400 dark:text-gray-600">{i + 1}</span>{/if}<span class="flex-1 text-gray-800 dark:text-gray-200">{@html highlightJson(line)}</span></div>{/each}</code></pre>
		</div>
	{:else}
		<div class="px-3 py-2 text-xs text-gray-500 dark:text-gray-400">
			{lines.length} lines
		</div>
	{/if}
</div>