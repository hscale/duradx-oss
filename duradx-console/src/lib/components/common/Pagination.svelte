<script lang="ts">
	import Button from '$holocene/Button.svelte';
	import type { PaginationState } from '$types/common';

	interface Props {
		pagination: PaginationState;
		showPageSize?: boolean;
		pageSizeOptions?: number[];
		compact?: boolean;
		onpagechange?: (page: number) => void;
		onpagesizechange?: (size: number) => void;
	}

	const {
		pagination,
		showPageSize = true,
		pageSizeOptions = [10, 25, 50, 100],
		compact = false,
		onpagechange,
		onpagesizechange
	}: Props = $props();

	function goToPage(page: number): void {
		if (page < 1 || page > pagination.totalPages) return;
		onpagechange?.(page);
	}

	function handlePageSizeChange(event: Event): void {
		const target = event.target as HTMLSelectElement;
		const size = parseInt(target.value, 10);
		onpagesizechange?.(size);
	}

	const startItem = $derived((pagination.page - 1) * pagination.pageSize + 1);
	const endItem = $derived(Math.min(pagination.page * pagination.pageSize, pagination.total));

	const visiblePages = $derived(() => {
		const pages: (number | 'ellipsis')[] = [];
		const total = pagination.totalPages;
		const current = pagination.page;

		if (total <= 7) {
			for (let i = 1; i <= total; i++) {
				pages.push(i);
			}
		} else {
			pages.push(1);

			if (current > 3) {
				pages.push('ellipsis');
			}

			const start = Math.max(2, current - 1);
			const end = Math.min(total - 1, current + 1);

			for (let i = start; i <= end; i++) {
				pages.push(i);
			}

			if (current < total - 2) {
				pages.push('ellipsis');
			}

			pages.push(total);
		}

		return pages;
	});
</script>

<div
	class="flex items-center justify-between border-t border-gray-200 bg-white px-4 py-3 dark:border-gray-700 dark:bg-gray-800 {compact
		? 'gap-2'
		: 'gap-4'}"
>
	<div class="flex items-center gap-4">
		{#if showPageSize}
			<div class="flex items-center gap-2">
				<label
					for="page-size"
					class="text-sm text-gray-700 dark:text-gray-300 {compact ? 'hidden sm:block' : ''}"
				>
					Show
				</label>
				<select
					id="page-size"
					class="rounded-md border border-gray-300 bg-white px-2 py-1 text-sm text-gray-900 focus:border-violet-500 focus:outline-none focus:ring-1 focus:ring-violet-500 dark:border-gray-600 dark:bg-gray-700 dark:text-gray-100"
					value={pagination.pageSize}
					onchange={handlePageSizeChange}
				>
					{#each pageSizeOptions as size}
						<option value={size}>{size}</option>
					{/each}
				</select>
				{#if !compact}
					<span class="text-sm text-gray-700 dark:text-gray-300">per page</span>
				{/if}
			</div>
		{/if}

		<div class="text-sm text-gray-700 dark:text-gray-300 {compact ? 'hidden sm:block' : ''}">
			{#if pagination.total > 0}
				Showing <span class="font-medium">{startItem}</span> to
				<span class="font-medium">{endItem}</span> of
				<span class="font-medium">{pagination.total}</span> results
			{:else}
				No results
			{/if}
		</div>
	</div>

	<nav class="flex items-center gap-1" aria-label="Pagination">
		<Button
			variant="ghost"
			size="sm"
			disabled={!pagination.hasPrev}
			onclick={() => goToPage(pagination.page - 1)}
			aria-label="Previous page"
		>
			<svg
				class="h-4 w-4"
				xmlns="http://www.w3.org/2000/svg"
				fill="none"
				viewBox="0 0 24 24"
				stroke="currentColor"
				stroke-width="2"
			>
				<path stroke-linecap="round" stroke-linejoin="round" d="M15 19l-7-7 7-7" />
			</svg>
			{#if !compact}
				<span>Prev</span>
			{/if}
		</Button>

		{#if !compact}
			<div class="hidden items-center gap-1 sm:flex">
				{#each visiblePages() as item, i}
					{#if item === 'ellipsis'}
						<span class="px-2 text-gray-500 dark:text-gray-400">...</span>
					{:else}
						<button
							type="button"
							class="min-w-[2rem] rounded-md px-3 py-1 text-sm font-medium transition-colors {item ===
							pagination.page
								? 'bg-violet-600 text-white'
								: 'text-gray-700 hover:bg-gray-100 dark:text-gray-300 dark:hover:bg-gray-700'}"
							onclick={() => goToPage(item)}
							aria-current={item === pagination.page ? 'page' : undefined}
						>
							{item}
						</button>
					{/if}
				{/each}
			</div>

			<span class="flex items-center gap-1 sm:hidden">
				<span class="text-sm text-gray-700 dark:text-gray-300">
					Page {pagination.page} of {pagination.totalPages}
				</span>
			</span>
		{:else}
			<span class="text-sm text-gray-700 dark:text-gray-300">
				{pagination.page}/{pagination.totalPages}
			</span>
		{/if}

		<Button
			variant="ghost"
			size="sm"
			disabled={!pagination.hasNext}
			onclick={() => goToPage(pagination.page + 1)}
			aria-label="Next page"
		>
			{#if !compact}
				<span>Next</span>
			{/if}
			<svg
				class="h-4 w-4"
				xmlns="http://www.w3.org/2000/svg"
				fill="none"
				viewBox="0 0 24 24"
				stroke="currentColor"
				stroke-width="2"
			>
				<path stroke-linecap="round" stroke-linejoin="round" d="M9 5l7 7-7 7" />
			</svg>
		</Button>
	</nav>
</div>