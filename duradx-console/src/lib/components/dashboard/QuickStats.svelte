<script lang="ts">
	import Card from '$holocene/Card.svelte';
	import Skeleton from '$holocene/Skeleton.svelte';

	interface QuickStat {
		label: string;
		value: string | number;
		change?: number;
		changeLabel?: string;
		icon?: string;
		href?: string;
	}

	interface Props {
		stats?: QuickStat[];
		loading?: boolean;
	}

	const { stats = [], loading = false }: Props = $props();

	const defaultStats: QuickStat[] = [
		{
			label: 'Active Workflows',
			value: 0,
			icon: 'M13 10V3L4 14h7v7l9-11h-7z',
			href: '/workflows?status=RUNNING'
		},
		{
			label: 'Queued',
			value: 0,
			icon: 'M19 11H5m14 0a2 2 0 012 2v6a2 2 0 01-2 2H5a2 2 0 01-2-2v-6a2 2 0 012-2m14 0V9a2 2 0 00-2-2M5 11V9a2 2 0 012-2m0 0V5a2 2 0 012-2h6a2 2 0 012 2v2M7 7h10',
			href: '/workflows?status=ENQUEUED'
		},
		{
			label: 'Failed Today',
			value: 0,
			icon: 'M12 9v2m0 4h.01m-6.938 4h13.856c1.54 0 2.502-1.667 1.732-3L13.732 4c-.77-1.333-2.694-1.333-3.464 0L3.34 16c-.77 1.333.192 3 1.732 3z',
			href: '/workflows?status=ERROR'
		},
		{
			label: 'Success Rate',
			value: '0%',
			icon: 'M9 12l2 2 4-4m6 2a9 9 0 11-18 0 9 9 0 0118 0z'
		}
	];

	const displayStats = $derived(stats.length > 0 ? stats : defaultStats);
</script>

<div class="grid grid-cols-1 gap-4 sm:grid-cols-2 lg:grid-cols-4">
	{#if loading}
		{#each Array(4) as _}
			<Card padding="md">
				<div class="flex items-center gap-4">
					<Skeleton variant="circular" width="3rem" height="3rem" />
					<div class="flex-1 space-y-2">
						<Skeleton variant="text" width="60%" height="0.75rem" />
						<Skeleton variant="text" width="40%" height="1.5rem" />
					</div>
				</div>
			</Card>
		{/each}
	{:else}
		{#each displayStats as stat (stat.label)}
			{@const Wrapper = stat.href ? 'a' : 'div'}
			<Card padding="md" hover={!!stat.href} clickable={!!stat.href}>
				<svelte:element
					this={Wrapper}
					href={stat.href}
					class="flex items-center gap-4 {stat.href ? 'block' : ''}"
				>
					{#if stat.icon}
						<div
							class="flex h-12 w-12 flex-shrink-0 items-center justify-center rounded-lg bg-violet-50 dark:bg-violet-900/30"
						>
							<svg
								class="h-6 w-6 text-violet-600 dark:text-violet-400"
								xmlns="http://www.w3.org/2000/svg"
								fill="none"
								viewBox="0 0 24 24"
								stroke="currentColor"
								stroke-width="2"
							>
								<path stroke-linecap="round" stroke-linejoin="round" d={stat.icon} />
							</svg>
						</div>
					{/if}
					<div class="min-w-0 flex-1">
						<p class="truncate text-sm text-gray-500 dark:text-gray-400">
							{stat.label}
						</p>
						<div class="flex items-baseline gap-2">
							<p class="text-2xl font-semibold text-gray-900 dark:text-gray-100">
								{typeof stat.value === 'number' ? stat.value.toLocaleString() : stat.value}
							</p>
							{#if stat.change !== undefined}
								<span
									class="inline-flex items-center text-sm font-medium {stat.change >= 0
										? 'text-green-600 dark:text-green-400'
										: 'text-red-600 dark:text-red-400'}"
								>
									{#if stat.change >= 0}
										<svg class="mr-0.5 h-4 w-4" fill="currentColor" viewBox="0 0 20 20">
											<path
												fill-rule="evenodd"
												d="M5.293 9.707a1 1 0 010-1.414l4-4a1 1 0 011.414 0l4 4a1 1 0 01-1.414 1.414L11 7.414V15a1 1 0 11-2 0V7.414L6.707 9.707a1 1 0 01-1.414 0z"
												clip-rule="evenodd"
											/>
										</svg>
									{:else}
										<svg class="mr-0.5 h-4 w-4" fill="currentColor" viewBox="0 0 20 20">
											<path
												fill-rule="evenodd"
												d="M14.707 10.293a1 1 0 010 1.414l-4 4a1 1 0 01-1.414 0l-4-4a1 1 0 111.414-1.414L9 12.586V5a1 1 0 012 0v7.586l2.293-2.293a1 1 0 011.414 0z"
												clip-rule="evenodd"
											/>
										</svg>
									{/if}
									{Math.abs(stat.change)}%
								</span>
							{/if}
						</div>
						{#if stat.changeLabel}
							<p class="mt-1 text-xs text-gray-500 dark:text-gray-400">
								{stat.changeLabel}
							</p>
						{/if}
					</div>
				</svelte:element>
			</Card>
		{/each}
	{/if}
</div>