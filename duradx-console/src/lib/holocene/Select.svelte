<script lang="ts">
	import type { HTMLSelectAttributes } from 'svelte/elements';

	type SelectSize = 'sm' | 'md' | 'lg';

	interface SelectOption {
		value: string;
		label: string;
		disabled?: boolean;
	}

	interface Props extends Omit<HTMLSelectAttributes, 'size'> {
		size?: SelectSize;
		error?: string | null;
		label?: string;
		hint?: string;
		value?: string;
		options?: SelectOption[];
		placeholder?: string;
	}

	const {
		size = 'md',
		error = null,
		label = '',
		hint = '',
		value = '',
		options = [],
		placeholder = '',
		id,
		class: className = '',
		...restProps
	}: Props = $props();

	const selectId = $derived(id ?? `select-${Math.random().toString(36).slice(2, 9)}`);

	const baseClasses =
		'block w-full rounded-md border bg-white text-gray-900 transition-colors focus:outline-none focus:ring-2 focus:ring-offset-0 disabled:cursor-not-allowed disabled:bg-gray-50 disabled:text-gray-500 dark:bg-gray-800 dark:text-gray-100 dark:disabled:bg-gray-900 appearance-none cursor-pointer';

	const sizeClasses: Record<SelectSize, string> = {
		sm: 'px-2.5 py-1.5 text-xs pr-8',
		md: 'px-3 py-2 text-sm pr-10',
		lg: 'px-4 py-2.5 text-base pr-12'
	};

	const stateClasses = $derived(
		error
			? 'border-red-300 focus:border-red-500 focus:ring-red-500 dark:border-red-600 dark:focus:border-red-500'
			: 'border-gray-300 focus:border-violet-500 focus:ring-violet-500 dark:border-gray-600 dark:focus:border-violet-400'
	);

	const classes = $derived(`${baseClasses} ${sizeClasses[size]} ${stateClasses} ${className}`);

	const iconSizeClasses: Record<SelectSize, string> = {
		sm: 'right-2 h-3 w-3',
		md: 'right-3 h-4 w-4',
		lg: 'right-4 h-5 w-5'
	};
</script>

<div class="w-full">
	{#if label}
		<label for={selectId} class="mb-1 block text-sm font-medium text-gray-700 dark:text-gray-300">
			{label}
		</label>
	{/if}

	<div class="relative">
		<select id={selectId} class={classes} {value} {...restProps}>
			{#if placeholder}
				<option value="" disabled>{placeholder}</option>
			{/if}
			{#each options as option}
				<option value={option.value} disabled={option.disabled}>{option.label}</option>
			{/each}
		</select>

		<div
			class="pointer-events-none absolute inset-y-0 flex items-center text-gray-500 dark:text-gray-400 {iconSizeClasses[
				size
			]}"
		>
			<svg
				class="h-full w-full"
				xmlns="http://www.w3.org/2000/svg"
				viewBox="0 0 20 20"
				fill="currentColor"
			>
				<path
					fill-rule="evenodd"
					d="M5.23 7.21a.75.75 0 011.06.02L10 11.168l3.71-3.938a.75.75 0 111.08 1.04l-4.25 4.5a.75.75 0 01-1.08 0l-4.25-4.5a.75.75 0 01.02-1.06z"
					clip-rule="evenodd"
				/>
			</svg>
		</div>
	</div>

	{#if error}
		<p class="mt-1 text-xs text-red-600 dark:text-red-400">{error}</p>
	{:else if hint}
		<p class="mt-1 text-xs text-gray-500 dark:text-gray-400">{hint}</p>
	{/if}
</div>