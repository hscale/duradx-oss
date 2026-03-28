<script lang="ts">
	import type { Snippet } from 'svelte';
	import type { HTMLAttributes } from 'svelte/elements';

	type BadgeVariant = 'default' | 'primary' | 'success' | 'warning' | 'error' | 'info';
	type BadgeSize = 'sm' | 'md' | 'lg';

	interface Props extends HTMLAttributes<HTMLSpanElement> {
		variant?: BadgeVariant;
		size?: BadgeSize;
		rounded?: boolean;
		children?: Snippet;
	}

	const {
		variant = 'default',
		size = 'md',
		rounded = false,
		children,
		class: className = '',
		...restProps
	}: Props = $props();

	const baseClasses = 'inline-flex items-center font-medium';

	const variantClasses: Record<BadgeVariant, string> = {
		default: 'bg-gray-100 text-gray-800 dark:bg-gray-700 dark:text-gray-300',
		primary: 'bg-violet-100 text-violet-800 dark:bg-violet-900 dark:text-violet-300',
		success: 'bg-green-100 text-green-800 dark:bg-green-900 dark:text-green-300',
		warning: 'bg-yellow-100 text-yellow-800 dark:bg-yellow-900 dark:text-yellow-300',
		error: 'bg-red-100 text-red-800 dark:bg-red-900 dark:text-red-300',
		info: 'bg-cyan-100 text-cyan-800 dark:bg-cyan-900 dark:text-cyan-300'
	};

	const sizeClasses: Record<BadgeSize, string> = {
		sm: 'px-1.5 py-0.5 text-xs',
		md: 'px-2 py-0.5 text-xs',
		lg: 'px-2.5 py-1 text-sm'
	};

	const roundedClass = $derived(rounded ? 'rounded-full' : 'rounded');

	const classes = $derived(`${baseClasses} ${variantClasses[variant]} ${sizeClasses[size]} ${roundedClass} ${className}`);
</script>

<span class={classes} {...restProps}>
	{#if children}
		{@render children()}
	{/if}
</span>