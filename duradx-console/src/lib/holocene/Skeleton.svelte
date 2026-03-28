<script lang="ts">
	import type { HTMLAttributes } from 'svelte/elements';

	type SkeletonVariant = 'text' | 'circular' | 'rectangular' | 'rounded';

	interface Props extends HTMLAttributes<HTMLDivElement> {
		variant?: SkeletonVariant;
		width?: string;
		height?: string;
		lines?: number;
		animated?: boolean;
	}

	const {
		variant = 'text',
		width,
		height,
		lines = 1,
		animated = true,
		class: className = '',
		...restProps
	}: Props = $props();

	const baseClasses = 'bg-gray-200 dark:bg-gray-700';
	const animationClass = $derived(animated ? 'animate-pulse' : '');

	const variantClasses: Record<SkeletonVariant, string> = {
		text: 'h-4 rounded',
		circular: 'rounded-full',
		rectangular: '',
		rounded: 'rounded-lg'
	};

	const defaultSizes: Record<SkeletonVariant, { width: string; height: string }> = {
		text: { width: '100%', height: '1rem' },
		circular: { width: '2.5rem', height: '2.5rem' },
		rectangular: { width: '100%', height: '4rem' },
		rounded: { width: '100%', height: '4rem' }
	};

	const computedWidth = $derived(width ?? defaultSizes[variant].width);
	const computedHeight = $derived(height ?? defaultSizes[variant].height);

	const classes = $derived(`${baseClasses} ${animationClass} ${variantClasses[variant]} ${className}`);
	const style = $derived(`width: ${computedWidth}; height: ${computedHeight};`);

	const lineArray = $derived(Array.from({ length: lines }, (_, i) => i));
</script>

{#if lines > 1}
	<div class="space-y-2" {...restProps}>
		{#each lineArray as i}
			<div
				class={classes}
				style="{style} {i === lineArray.length - 1 ? 'width: 80%;' : ''}"
			></div>
		{/each}
	</div>
{:else}
	<div class={classes} {style} {...restProps}></div>
{/if}