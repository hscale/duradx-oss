<script lang="ts">
	interface BreadcrumbItem {
		label: string;
		href?: string;
	}

	interface Props {
		items: BreadcrumbItem[];
	}

	const { items }: Props = $props();
</script>

<nav aria-label="Breadcrumb" class="flex items-center gap-1.5 text-sm text-gray-500 dark:text-gray-400">
	{#each items as item, i}
		{#if i > 0}
			<span class="text-gray-300 dark:text-gray-600">/</span>
		{/if}
		{#if item.href}
			<a href={item.href} class="hover:text-gray-700 dark:hover:text-gray-200">{item.label}</a>
		{:else}
			<span class="font-medium text-gray-900 dark:text-white">{item.label}</span>
		{/if}
	{/each}
</nav>
