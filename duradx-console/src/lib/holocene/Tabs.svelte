<script lang="ts">
	import type { Snippet } from 'svelte';

	interface Tab {
		id: string;
		label: string;
		disabled?: boolean;
		count?: number;
	}

	interface Props {
		tabs: Tab[];
		activeTab?: string;
		variant?: 'underline' | 'pills' | 'boxed';
		fullWidth?: boolean;
		size?: 'sm' | 'md' | 'lg';
		ontabchange?: (tabId: string) => void;
		children?: Snippet<[{ activeTab: string }]>;
	}

	const {
		tabs,
		activeTab = $bindable(tabs[0]?.id ?? ''),
		variant = 'underline',
		fullWidth = false,
		size = 'md',
		ontabchange,
		children
	}: Props = $props();

	function selectTab(tabId: string): void {
		const tab = tabs.find((t) => t.id === tabId);
		if (tab?.disabled) return;

		activeTab = tabId;
		ontabchange?.(tabId);
	}

	function handleKeydown(event: KeyboardEvent, tabId: string): void {
		if (event.key === 'Enter' || event.key === ' ') {
			event.preventDefault();
			selectTab(tabId);
		}

		const currentIndex = tabs.findIndex((t) => t.id === tabId);

		if (event.key === 'ArrowRight' || event.key === 'ArrowDown') {
			event.preventDefault();
			const nextIndex = (currentIndex + 1) % tabs.length;
			const nextTab = tabs[nextIndex];
			if (nextTab && !nextTab.disabled) {
				selectTab(nextTab.id);
			}
		}

		if (event.key === 'ArrowLeft' || event.key === 'ArrowUp') {
			event.preventDefault();
			const prevIndex = (currentIndex - 1 + tabs.length) % tabs.length;
			const prevTab = tabs[prevIndex];
			if (prevTab && !prevTab.disabled) {
				selectTab(prevTab.id);
			}
		}
	}

	const sizeClasses: Record<'sm' | 'md' | 'lg', string> = {
		sm: 'px-2.5 py-1.5 text-xs',
		md: 'px-4 py-2 text-sm',
		lg: 'px-6 py-3 text-base'
	};

	const baseTabClasses = 'font-medium transition-colors focus:outline-none focus-visible:ring-2 focus-visible:ring-violet-500 focus-visible:ring-offset-2';

	const variantClasses: Record<'underline' | 'pills' | 'boxed', { container: string; tab: string; active: string; inactive: string }> = {
		underline: {
			container: 'border-b border-gray-200 dark:border-gray-700',
			tab: 'border-b-2 -mb-px',
			active: 'border-violet-500 text-violet-600 dark:text-violet-400',
			inactive: 'border-transparent text-gray-500 hover:text-gray-700 hover:border-gray-300 dark:text-gray-400 dark:hover:text-gray-300'
		},
		pills: {
			container: 'space-x-2',
			tab: 'rounded-md',
			active: 'bg-violet-100 text-violet-700 dark:bg-violet-900 dark:text-violet-300',
			inactive: 'text-gray-500 hover:text-gray-700 hover:bg-gray-100 dark:text-gray-400 dark:hover:text-gray-300 dark:hover:bg-gray-800'
		},
		boxed: {
			container: 'bg-gray-100 dark:bg-gray-800 p-1 rounded-lg',
			tab: 'rounded-md',
			active: 'bg-white text-gray-900 shadow dark:bg-gray-700 dark:text-gray-100',
			inactive: 'text-gray-500 hover:text-gray-700 dark:text-gray-400 dark:hover:text-gray-300'
		}
	};

	const variantConfig = $derived(variantClasses[variant]);
	const containerClasses = $derived(`flex ${fullWidth ? 'w-full' : ''} ${variantConfig.container}`);
</script>

<div class="w-full">
	<div class={containerClasses} role="tablist" aria-orientation="horizontal">
		{#each tabs as tab (tab.id)}
			{@const isActive = activeTab === tab.id}
			{@const isDisabled = tab.disabled ?? false}
			<button
				type="button"
				role="tab"
				aria-selected={isActive}
				aria-controls={`tabpanel-${tab.id}`}
				aria-disabled={isDisabled}
				tabindex={isActive ? 0 : -1}
				class="{baseTabClasses} {sizeClasses[size]} {variantConfig.tab} {isActive ? variantConfig.active : variantConfig.inactive} {fullWidth ? 'flex-1 justify-center' : ''} {isDisabled ? 'opacity-50 cursor-not-allowed' : 'cursor-pointer'} inline-flex items-center gap-2"
				onclick={() => selectTab(tab.id)}
				onkeydown={(e) => handleKeydown(e, tab.id)}
				disabled={isDisabled}
			>
				<span>{tab.label}</span>
				{#if tab.count !== undefined}
					<span
						class="inline-flex items-center justify-center rounded-full px-2 py-0.5 text-xs font-medium {isActive
							? 'bg-violet-200 text-violet-800 dark:bg-violet-800 dark:text-violet-200'
							: 'bg-gray-200 text-gray-600 dark:bg-gray-700 dark:text-gray-400'}"
					>
						{tab.count}
					</span>
				{/if}
			</button>
		{/each}
	</div>

	{#if children}
		<div class="mt-4" role="tabpanel" id={`tabpanel-${activeTab}`} aria-labelledby={activeTab}>
			{@render children({ activeTab })}
		</div>
	{/if}
</div>