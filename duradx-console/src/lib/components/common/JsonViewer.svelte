<script lang="ts">
	interface Props {
		data: unknown;
		expanded?: boolean;
		maxHeight?: string;
		label?: string;
		copyable?: boolean;
	}

	const {
		data,
		expanded = $bindable(false),
		maxHeight = '300px',
		label = '',
		copyable = true
	}: Props = $props();

	let copied = $state(false);

	const formattedJson = $derived(() => {
		try {
			if (data === null || data === undefined) {
				return 'null';
			}
			return JSON.stringify(data, null, 2);
		} catch {
			return String(data);
		}
	});

	const lineCount = $derived(() => {
		const json = formattedJson();
		return json.split('\n').length;
	});

	const isLarge = $derived(lineCount() > 10);

	async function copyToClipboard(): Promise<void> {
		try {
			await navigator.clipboard.writeText(formattedJson());
			copied = true;
			setTimeout(() => {
				copied = false;
			}, 2000);
		} catch {
			// Clipboard API not available
		}
	}

	function toggle(): void {
		expanded = !expanded;
	}
</script>

<div class="w-full rounded-md border border-gray-200 bg-gray-50 dark:border-gray-700 dark:bg-gray-900">
	{#if label || isLarge || copyable}
		<div
			class="flex items-center justify-between border-b border-gray-200 px-3 py-2 dark:border-gray-700"
		>
			<div class="flex items-center gap-2">
				{#if label}
					<span class="text-xs font-medium text-gray-500 dark:text-gray-400">{label}</span>
				{/if}
				{#if isLarge}
					<button
						type="button"
						class="text-xs text-violet-600 hover:text-violet-700 dark:text-violet-400 dark:hover:text-violet-300"
						onclick={toggle}
					>
						{expanded ? 'Collapse' : 'Expand'}
					</button>
				{/if}
			</div>
			{#if copyable}
				<button
					type="button"
					class="inline-flex items-center gap-1 rounded px-2 py-1 text-xs text-gray-500 hover:bg-gray-200 hover:text-gray-700 dark:text-gray-400 dark:hover:bg-gray-800 dark:hover:text-gray-300"
					onclick={copyToClipboard}
				>
					{#if copied}
						<svg
							class="h-3.5 w-3.5 text-green-500"
							xmlns="http://www.w3.org/2000/svg"
							fill="none"
							viewBox="0 0 24 24"
							stroke="currentColor"
							stroke-width="2"
						>
							<path stroke-linecap="round" stroke-linejoin="round" d="M5 13l4 4L19 7" />
						</svg>
						<span>Copied</span>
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
						<span>Copy</span>
					{/if}
				</button>
			{/if}
		</div>
	{/if}

	<div
		class="overflow-auto p-3"
		style="max-height: {expanded ||