<script lang="ts">
	import type { Snippet } from 'svelte';
	import type { HTMLTableAttributes } from 'svelte/elements';

	interface Props extends HTMLTableAttributes {
		striped?: boolean;
		hoverable?: boolean;
		compact?: boolean;
		bordered?: boolean;
		stickyHeader?: boolean;
		header?: Snippet;
		children?: Snippet;
		footer?: Snippet;
		empty?: Snippet;
		isEmpty?: boolean;
	}

	const {
		striped = false,
		hoverable = true,
		compact = false,
		bordered = false,
		stickyHeader = false,
		header,
		children,
		footer,
		empty,
		isEmpty = false,
		class: className = '',
		...restProps
	}: Props = $props();

	const wrapperClasses = $derived(
		[
			'overflow-x-auto rounded-lg',
			bordered ? 'border border-gray-200 dark:border-gray-700' : ''
		]
			.filter(Boolean)
			.join(' ')
	);

	const tableClasses = $derived(
		[
			'min-w-full divide-y divide-gray-200 dark:divide-gray-700',
			className
		]
			.filter(Boolean)
			.join(' ')
	);

	const theadClasses = $derived(
		[
			'bg-gray-50 dark:bg-gray-800/50',
			stickyHeader ? 'sticky top-0 z-10' : ''
		]
			.filter(Boolean)
			.join(' ')
	);

	const tbodyClasses = $derived(
		[
			'divide-y divide-gray-200 bg-white dark:divide-gray-700 dark:bg-gray-800',
			striped ? '[&>tr:nth-child(even)]:bg-gray-50 dark:[&>tr:nth-child(even)]:bg-gray-800/50' : '',
			hoverable ? '[&>tr]:hover:bg-gray-50 dark:[&>tr]:hover:bg-gray-700/50' : ''
		]
			.filter(Boolean)
			.join(' ')
	);
</script>

<div class={wrapperClasses}>
	{#if isEmpty && empty}
		{@render empty()}
	{:else}
		<table class={tableClasses} {...restProps}>
			{#if header}
				<thead class={theadClasses}>
					{@render header()}
				</thead>
			{/if}

			{#if children}
				<tbody class={tbodyClasses}>
					{@render children()}
				</tbody>
			{/if}

			{#if footer}
				<tfoot class="bg-gray-50 dark:bg-gray-800/50">
					{@render footer()}
				</tfoot>
			{/if}
		</table>
	{/if}
</div>

