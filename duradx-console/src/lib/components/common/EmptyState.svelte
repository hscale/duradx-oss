<script lang="ts">
	interface Props {
		title: string;
		description?: string;
		actionLabel?: string;
		onaction?: () => void;
		icon?: string;
	}

	const {
		title,
		description,
		actionLabel,
		onaction,
		icon = 'M3 7v10a2 2 0 002 2h14a2 2 0 002-2V9a2 2 0 00-2-2h-6l-2-2H5a2 2 0 00-2 2z'
	}: Props = $props();
</script>

<div class="flex flex-col items-center justify-center py-16 text-center">
	<div class="mb-4 flex h-16 w-16 items-center justify-center rounded-full bg-gray-100 dark:bg-gray-800">
		<svg
			class="h-8 w-8 text-gray-400 dark:text-gray-500"
			xmlns="http://www.w3.org/2000/svg"
			fill="none"
			viewBox="0 0 24 24"
			stroke="currentColor"
			stroke-width="1.5"
		>
			<path stroke-linecap="round" stroke-linejoin="round" d={icon} />
		</svg>
	</div>
	<h3 class="text-sm font-semibold text-gray-900 dark:text-white">{title}</h3>
	{#if description}
		<p class="mt-1 max-w-sm text-sm text-gray-500 dark:text-gray-400">{description}</p>
	{/if}
	{#if actionLabel && onaction}
		<button
			type="button"
			onclick={onaction}
			class="mt-4 inline-flex items-center rounded-lg bg-violet-600 px-4 py-2 text-sm font-medium text-white hover:bg-violet-700 dark:bg-violet-500 dark:hover:bg-violet-600"
		>
			{actionLabel}
		</button>
	{/if}
</div>
