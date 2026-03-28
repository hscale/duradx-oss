<script lang="ts">
	import type { Snippet } from 'svelte';
	import type { HTMLAttributes } from 'svelte/elements';

	type CardVariant = 'default' | 'bordered' | 'elevated';
	type CardPadding = 'none' | 'sm' | 'md' | 'lg';

	interface Props extends HTMLAttributes<HTMLDivElement> {
		variant?: CardVariant;
		padding?: CardPadding;
		hover?: boolean;
		clickable?: boolean;
		header?: Snippet;
		footer?: Snippet;
		children?: Snippet;
	}

	const {
		variant = 'default',
		padding = 'md',
		hover = false,
		clickable = false,
		header,
		footer,
		children,
		class: className = '',
		...restProps
	}: Props = $props();

	const baseClasses = 'rounded-lg bg-white dark:bg-gray-800';

	const variantClasses: Record<CardVariant, string> = {
		default: 'border border-gray-200 dark:border-gray-700',
		bordered: 'border-2 border-gray-300 dark:border-gray-600',
		elevated: 'shadow-md dark:shadow-gray-900/50'
	};

	const paddingClasses: Record<CardPadding, string> = {
		none: '',
		sm: 'p-3',
		md: 'p-4',
		lg: 'p-6'
	};

	const hoverClass = $derived(hover ? 'hover:shadow-lg transition-shadow duration-200' : '');
	const clickableClass = $derived(clickable ? 'cursor-pointer' : '');

	const classes = $derived(`${baseClasses} ${variantClasses[variant]} ${hoverClass} ${clickableClass} ${className}`);
	const contentClasses = $derived(paddingClasses[padding]);
</script>

<div class={classes} {...restProps}>
	{#if header}
		<div
			class="border-b border-gray-200 px-4 py-3 dark:border-gray-700 {padding === 'lg'
				? 'px-6 py-4'
				: ''}"
		>
			{@render header()}
		</div>
	{/if}

	{#if children}
		<div class={contentClasses}>
			{@render children()}
		</div>
	{/if}

	{#if footer}
		<div
			class="border-t border-gray-200 px-4 py-3 dark:border-gray-700 {padding === 'lg'
				? 'px-6 py-4'
				: ''}"
		>
			{@render footer()}
		</div>
	{/if}
</div>