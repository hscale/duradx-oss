<script lang="ts">
	import type { HTMLInputAttributes } from 'svelte/elements';

	type InputSize = 'sm' | 'md' | 'lg';

	interface Props extends Omit<HTMLInputAttributes, 'size'> {
		size?: InputSize;
		error?: string | null;
		label?: string;
		hint?: string;
		value?: string;
	}

	const {
		size = 'md',
		error = null,
		label = '',
		hint = '',
		value = '',
		id,
		class: className = '',
		...restProps
	}: Props = $props();

	const inputId = $derived(id ?? `input-${Math.random().toString(36).slice(2, 9)}`);

	const baseClasses =
		'block w-full rounded-md border bg-white text-gray-900 placeholder-gray-400 transition-colors focus:outline-none focus:ring-2 focus:ring-offset-0 disabled:cursor-not-allowed disabled:bg-gray-50 disabled:text-gray-500 dark:bg-gray-800 dark:text-gray-100 dark:placeholder-gray-500 dark:disabled:bg-gray-900';

	const sizeClasses: Record<InputSize, string> = {
		sm: 'px-2.5 py-1.5 text-xs',
		md: 'px-3 py-2 text-sm',
		lg: 'px-4 py-2.5 text-base'
	};

	const stateClasses = $derived(
		error
			? 'border-red-300 focus:border-red-500 focus:ring-red-500 dark:border-red-600 dark:focus:border-red-500'
			: 'border-gray-300 focus:border-violet-500 focus:ring-violet-500 dark:border-gray-600 dark:focus:border-violet-400'
	);

	const classes = $derived(`${baseClasses} ${sizeClasses[size]} ${stateClasses} ${className}`);
</script>

<div class="w-full">
	{#if label}
		<label for={inputId} class="mb-1 block text-sm font-medium text-gray-700 dark:text-gray-300">
			{label}
		</label>
	{/if}

	<input id={inputId} class={classes} {value} {...restProps} />

	{#if error}
		<p class="mt-1 text-xs text-red-600 dark:text-red-400">{error}</p>
	{:else if hint}
		<p class="mt-1 text-xs text-gray-500 dark:text-gray-400">{hint}</p>
	{/if}
</div>