<script lang="ts">
	import { page } from '$app/state';
	import { healthStore } from '$stores/health.svelte';
	import { settingsStore } from '$stores/settings.svelte';

	interface NavItem {
		href: string;
		label: string;
		icon: string;
		badge?: number;
	}

	interface Props {
		collapsed?: boolean;
		oncollapse?: (collapsed: boolean) => void;
	}

	const { collapsed = false, oncollapse }: Props = $props();

	const navItems: NavItem[] = [
		{
			href: '/',
			label: 'Dashboard',
			icon: 'M3 12l2-2m0 0l7-7 7 7M5 10v10a1 1 0 001 1h3m10-11l2 2m-2-2v10a1 1 0 01-1 1h-3m-6 0a1 1 0 001-1v-4a1 1 0 011-1h2a1 1 0 011 1v4a1 1 0 001 1m-6 0h6'
		},
		{
			href: '/workflows',
			label: 'Workflows',
			icon: 'M9 5H7a2 2 0 00-2 2v12a2 2 0 002 2h10a2 2 0 002-2V7a2 2 0 00-2-2h-2M9 5a2 2 0 002 2h2a2 2 0 002-2M9 5a2 2 0 012-2h2a2 2 0 012 2m-3 7h3m-3 4h3m-6-4h.01M9 16h.01'
		},
		{
			href: '/queues',
			label: 'Queues',
			icon: 'M19 11H5m14 0a2 2 0 012 2v6a2 2 0 01-2 2H5a2 2 0 01-2-2v-6a2 2 0 012-2m14 0V9a2 2 0 00-2-2M5 11V9a2 2 0 012-2m0 0V5a2 2 0 012-2h6a2 2 0 012 2v2M7 7h10'
		},
		{
			href: '/workers',
			label: 'Workers',
			icon: 'M5 12h14M5 12a2 2 0 01-2-2V6a2 2 0 012-2h14a2 2 0 012 2v4a2 2 0 01-2 2M5 12a2 2 0 00-2 2v4a2 2 0 002 2h14a2 2 0 002-2v-4a2 2 0 00-2-2m-2-4h.01M17 16h.01'
		},
		{
			href: '/schedules',
			label: 'Schedules',
			icon: 'M8 7V3m8 4V3m-9 8h10M5 21h14a2 2 0 002-2V7a2 2 0 00-2-2H5a2 2 0 00-2 2v12a2 2 0 002 2z'
		},
		{
			href: '/builder',
			label: 'Builder',
			icon: 'M11 4a2 2 0 114 0v1a1 1 0 001 1h3a1 1 0 011 1v3a1 1 0 01-1 1h-1a2 2 0 100 4h1a1 1 0 011 1v3a1 1 0 01-1 1h-3a1 1 0 01-1-1v-1a2 2 0 10-4 0v1a1 1 0 01-1 1H7a1 1 0 01-1-1v-3a1 1 0 00-1-1H4a2 2 0 110-4h1a1 1 0 001-1V7a1 1 0 011-1h3a1 1 0 001-1V4z'
		},
		{
			href: '/admin',
			label: 'Admin',
			icon: 'M12 6V4m0 2a2 2 0 100 4m0-4a2 2 0 110 4m-6 8a2 2 0 100-4m0 4a2 2 0 110-4m0 4v2m0-6V4m6 6v10m6-2a2 2 0 100-4m0 4a2 2 0 110-4m0 4v2m0-6V4'
		}
	];

	const bottomNavItems: NavItem[] = [
		{
			href: '/settings',
			label: 'Settings',
			icon: 'M10.325 4.317c.426-1.756 2.924-1.756 3.35 0a1.724 1.724 0 002.573 1.066c1.543-.94 3.31.826 2.37 2.37a1.724 1.724 0 001.065 2.572c1.756.426 1.756 2.924 0 3.35a1.724 1.724 0 00-1.066 2.573c.94 1.543-.826 3.31-2.37 2.37a1.724 1.724 0 00-2.572 1.065c-.426 1.756-2.924 1.756-3.35 0a1.724 1.724 0 00-2.573-1.066c-1.543.94-3.31-.826-2.37-2.37a1.724 1.724 0 00-1.065-2.572c-1.756-.426-1.756-2.924 0-3.35a1.724 1.724 0 001.066-2.573c-.94-1.543.826-3.31 2.37-2.37.996.608 2.296.07 2.572-1.065z M15 12a3 3 0 11-6 0 3 3 0 016 0z'
		}
	];

	function isActive(href: string): boolean {
		const currentPath = page.url.pathname;
		if (href === '/') {
			return currentPath === '/';
		}
		return currentPath.startsWith(href);
	}

	function toggleCollapse(): void {
		oncollapse?.(!collapsed);
	}

	function toggleDark(): void {
		const next = settingsStore.theme === 'dark' ? 'light' : 'dark';
		settingsStore.setTheme(next);
	}

	const isDark = $derived(settingsStore.theme === 'dark');
</script>

<aside
	class="fixed inset-y-0 left-0 z-30 flex flex-col border-r border-gray-200 bg-white transition-all duration-200 dark:border-gray-700 dark:bg-gray-800 {collapsed
		? 'w-16'
		: 'w-64'}"
>
	<!-- Logo -->
	<div class="flex h-14 items-center justify-between border-b border-gray-200 px-4 dark:border-gray-700">
		{#if !collapsed}
			<a href="/" class="flex items-center gap-2">
				<img
					src="/logo-icon.svg"
					alt="DuraDX logo"
					class="h-8 w-8 flex-shrink-0"
					width="32"
					height="32"
				/>
				<span class="text-lg font-semibold text-gray-900 dark:text-white">DuraDX</span>
			</a>
		{:else}
			<a href="/" class="mx-auto flex h-8 w-8 items-center justify-center" aria-label="DuraDX Home">
				<img
					src="/logo-icon.svg"
					alt="DuraDX logo"
					class="h-8 w-8"
					width="32"
					height="32"
				/>
			</a>
		{/if}
	</div>

	<!-- Navigation -->
	<nav class="flex-1 overflow-y-auto px-2 py-4">
		<ul class="space-y-1">
			{#each navItems as item}
				{@const active = isActive(item.href)}
				<li>
					<a
						href={item.href}
						class="flex items-center gap-3 rounded-lg px-3 py-2 text-sm font-medium transition-colors {active
							? 'bg-violet-50 text-violet-700 dark:bg-violet-900/50 dark:text-violet-300'
							: 'text-gray-700 hover:bg-gray-100 dark:text-gray-300 dark:hover:bg-gray-700'}"
						title={collapsed ? item.label : undefined}
					>
						<svg
							class="h-5 w-5 flex-shrink-0 {active
								? 'text-violet-600 dark:text-violet-400'
								: 'text-gray-400 dark:text-gray-500'}"
							xmlns="http://www.w3.org/2000/svg"
							fill="none"
							viewBox="0 0 24 24"
							stroke="currentColor"
							stroke-width="2"
						>
							<path stroke-linecap="round" stroke-linejoin="round" d={item.icon} />
						</svg>
						{#if !collapsed}
							<span class="flex-1">{item.label}</span>
							{#if item.badge !== undefined && item.badge > 0}
								<span
									class="inline-flex items-center justify-center rounded-full bg-violet-100 px-2 py-0.5 text-xs font-medium text-violet-800 dark:bg-violet-900 dark:text-violet-200"
								>
									{item.badge}
								</span>
							{/if}
						{/if}
					</a>
				</li>
			{/each}
		</ul>
	</nav>

	<!-- Bottom Navigation -->
	<div class="border-t border-gray-200 px-2 py-4 dark:border-gray-700">
		<!-- Health Indicator -->
		{#if !collapsed}
			<a
				href="/settings"
				class="mb-3 flex items-center gap-2 rounded-lg px-3 py-2 text-xs text-gray-500 transition-colors hover:bg-gray-100 dark:text-gray-400 dark:hover:bg-gray-700"
				title="System health"
			>
				<span
					class="relative flex h-2 w-2 flex-shrink-0"
					title={healthStore.isConnected ? 'Connected' : 'Disconnected'}
				>
					{#if healthStore.isConnected}
						<span class="absolute inline-flex h-full w-full animate-ping rounded-full bg-green-400 opacity-75"></span>
						<span class="relative inline-flex h-2 w-2 rounded-full bg-green-500"></span>
					{:else}
						<span class="relative inline-flex h-2 w-2 rounded-full bg-red-500"></span>
					{/if}
				</span>
				<span>{healthStore.isConnected ? 'Connected' : 'Disconnected'}</span>
			</a>
		{:else}
			<a
				href="/settings"
				class="mb-3 flex items-center justify-center rounded-lg px-3 py-2 transition-colors hover:bg-gray-100 dark:hover:bg-gray-700"
				title={healthStore.isConnected ? 'Connected' : 'Disconnected'}
			>
				<span class="relative flex h-2 w-2">
					{#if healthStore.isConnected}
						<span class="absolute inline-flex h-full w-full animate-ping rounded-full bg-green-400 opacity-75"></span>
						<span class="relative inline-flex h-2 w-2 rounded-full bg-green-500"></span>
					{:else}
						<span class="relative inline-flex h-2 w-2 rounded-full bg-red-500"></span>
					{/if}
				</span>
			</a>
		{/if}

		<ul class="space-y-1">
			{#each bottomNavItems as item}
				{@const active = isActive(item.href)}
				<li>
					<a
						href={item.href}
						class="flex items-center gap-3 rounded-lg px-3 py-2 text-sm font-medium transition-colors {active
							? 'bg-violet-50 text-violet-700 dark:bg-violet-900/50 dark:text-violet-300'
							: 'text-gray-700 hover:bg-gray-100 dark:text-gray-300 dark:hover:bg-gray-700'}"
						title={collapsed ? item.label : undefined}
					>
						<svg
							class="h-5 w-5 flex-shrink-0 {active
								? 'text-violet-600 dark:text-violet-400'
								: 'text-gray-400 dark:text-gray-500'}"
							xmlns="http://www.w3.org/2000/svg"
							fill="none"
							viewBox="0 0 24 24"
							stroke="currentColor"
							stroke-width="2"
						>
							<path stroke-linecap="round" stroke-linejoin="round" d={item.icon} />
						</svg>
						{#if !collapsed}
							<span>{item.label}</span>
						{/if}
					</a>
				</li>
			{/each}
		</ul>

		<!-- Dark mode toggle + Collapse Toggle -->
		<div class="mt-4 flex items-center gap-1 {collapsed ? 'flex-col' : ''}">
			<button
				type="button"
				class="flex flex-1 items-center justify-center rounded-lg px-3 py-2 text-sm font-medium text-gray-500 transition-colors hover:bg-gray-100 dark:text-gray-400 dark:hover:bg-gray-700"
				onclick={toggleDark}
				aria-label={isDark ? 'Switch to light mode' : 'Switch to dark mode'}
				title={isDark ? 'Light mode' : 'Dark mode'}
			>
				{#if isDark}
					<!-- Sun icon -->
					<svg class="h-5 w-5 shrink-0" xmlns="http://www.w3.org/2000/svg" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2">
						<path stroke-linecap="round" stroke-linejoin="round" d="M12 3v1m0 16v1m9-9h-1M4 12H3m15.364-6.364l-.707.707M6.343 17.657l-.707.707M17.657 17.657l-.707-.707M6.343 6.343l-.707-.707M12 8a4 4 0 100 8 4 4 0 000-8z" />
					</svg>
					{#if !collapsed}<span class="ml-2">Light</span>{/if}
				{:else}
					<!-- Moon icon -->
					<svg class="h-5 w-5 shrink-0" xmlns="http://www.w3.org/2000/svg" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2">
						<path stroke-linecap="round" stroke-linejoin="round" d="M21 12.79A9 9 0 1111.21 3a7 7 0 009.79 9.79z" />
					</svg>
					{#if !collapsed}<span class="ml-2">Dark</span>{/if}
				{/if}
			</button>

			<button
				type="button"
				class="flex items-center justify-center rounded-lg px-3 py-2 text-sm font-medium text-gray-500 transition-colors hover:bg-gray-100 dark:text-gray-400 dark:hover:bg-gray-700 {collapsed ? 'w-full' : ''}"
				onclick={toggleCollapse}
				aria-label={collapsed ? 'Expand sidebar' : 'Collapse sidebar'}
				title={collapsed ? 'Expand' : 'Collapse'}
			>
				<svg
					class="h-5 w-5 transition-transform {collapsed ? 'rotate-180' : ''}"
					xmlns="http://www.w3.org/2000/svg"
					fill="none"
					viewBox="0 0 24 24"
					stroke="currentColor"
					stroke-width="2"
				>
					<path stroke-linecap="round" stroke-linejoin="round" d="M11 19l-7-7 7-7m8 14l-7-7 7-7" />
				</svg>
				{#if !collapsed}
					<span class="ml-2">Collapse</span>
				{/if}
			</button>
		</div>
	</div>
</aside>