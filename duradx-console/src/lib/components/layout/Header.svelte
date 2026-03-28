<script lang="ts">
	import Button from '$holocene/Button.svelte';
	import { settingsStore } from '$stores/settings.svelte';
	import { healthStore } from '$stores/health.svelte';

	interface Props {
		title?: string;
		showSettings?: boolean;
	}

	const { title = 'DuraDX Console', showSettings = true }: Props = $props();

	function toggleTheme(): void {
		const currentTheme = settingsStore.theme;
		if (currentTheme === 'light') {
			settingsStore.setTheme('dark');
		} else if (currentTheme === 'dark') {
			settingsStore.setTheme('system');
		} else {
			settingsStore.setTheme('light');
		}
	}

	const themeIcon = $derived(() => {
		const theme = settingsStore.theme;
		if (theme === 'light') {
			return 'M12 3v1m0 16v1m9-9h-1M4 12H3m15.364 6.364l-.707-.707M6.343 6.343l-.707-.707m12.728 0l-.707.707M6.343 17.657l-.707.707M16 12a4 4 0 11-8 0 4 4 0 018 0z';
		} else if (theme === 'dark') {
			return 'M20.354 15.354A9 9 0 018.646 3.646 9.003 9.003 0 0012 21a9.003 9.003 0 008.354-5.646z';
		} else {
			return 'M9.75 17L9 20l-1 1h8l-1-1-.75-3M3 13h18M5 17h14a2 2 0 002-2V5a2 2 0 00-2-2H5a2 2 0 00-2 2v10a2 2 0 002 2z';
		}
	});

	const themeLabel = $derived(() => {
		const theme = settingsStore.theme;
		if (theme === 'light') return 'Light';
		if (theme === 'dark') return 'Dark';
		return 'System';
	});

	const healthStatus = $derived(healthStore.status);
	const healthColor = $derived(() => {
		if (healthStatus === 'healthy') return 'bg-green-500';
		if (healthStatus === 'unhealthy') return 'bg-red-500';
		return 'bg-gray-400';
	});
</script>

<header
	class="sticky top-0 z-40 border-b border-gray-200 bg-white dark:border-gray-700 dark:bg-gray-800"
>
	<div class="flex h-14 items-center justify-between px-4 sm:px-6">
		<div class="flex items-center gap-4">
			<a href="/" class="flex items-center gap-2">
					<img
						src="/logo-icon.svg"
						alt="DuraDX logo"
						class="h-8 w-8 flex-shrink-0"
						width="32"
						height="32"
					/>
					<span class="text-lg font-semibold text-gray-900 dark:text-white">{title}</span>
				</a>

			<div class="hidden items-center gap-1 sm:flex">
				<span class="h-2 w-2 rounded-full {healthColor()}"></span>
				<span class="text-xs text-gray-500 dark:text-gray-400">
					{healthStatus === 'healthy' ? 'Connected' : healthStatus === 'unhealthy' ? 'Disconnected' : 'Unknown'}
				</span>
			</div>
		</div>

		<nav class="flex items-center gap-2">
			<a
				href="/"
				class="rounded-md px-3 py-2 text-sm font-medium text-gray-700 hover:bg-gray-100 hover:text-gray-900 dark:text-gray-300 dark:hover:bg-gray-700 dark:hover:text-white"
			>
				Dashboard
			</a>
			<a
				href="/workflows"
				class="rounded-md px-3 py-2 text-sm font-medium text-gray-700 hover:bg-gray-100 hover:text-gray-900 dark:text-gray-300 dark:hover:bg-gray-700 dark:hover:text-white"
			>
				Workflows
			</a>
			<a
				href="/queues"
				class="rounded-md px-3 py-2 text-sm font-medium text-gray-700 hover:bg-gray-100 hover:text-gray-900 dark:text-gray-300 dark:hover:bg-gray-700 dark:hover:text-white"
			>
				Queues
			</a>
		</nav>

		{#if showSettings}
			<div class="flex items-center gap-2">
				<Button variant="ghost" size="sm" onclick={toggleTheme} aria-label="Toggle theme">
					<svg
						class="h-4 w-4"
						xmlns="http://www.w3.org/2000/svg"
						fill="none"
						viewBox="0 0 24 24"
						stroke="currentColor"
						stroke-width="2"
					>
						<path stroke-linecap="round" stroke-linejoin="round" d={themeIcon()} />
					</svg>
					<span class="hidden sm:inline">{themeLabel()}</span>
				</Button>

				<a href="/settings">
					<Button variant="ghost" size="sm" aria-label="Settings">
						<svg
							class="h-4 w-4"
							xmlns="http://www.w3.org/2000/svg"
							fill="none"
							viewBox="0 0 24 24"
							stroke="currentColor"
							stroke-width="2"
						>
							<path
								stroke-linecap="round"
								stroke-linejoin="round"
								d="M10.325 4.317c.426-1.756 2.924-1.756 3.35 0a1.724 1.724 0 002.573 1.066c1.543-.94 3.31.826 2.37 2.37a1.724 1.724 0 001.065 2.572c1.756.426 1.756 2.924 0 3.35a1.724 1.724 0 00-1.066 2.573c.94 1.543-.826 3.31-2.37 2.37a1.724 1.724 0 00-2.572 1.065c-.426 1.756-2.924 1.756-3.35 0a1.724 1.724 0 00-2.573-1.066c-1.543.94-3.31-.826-2.37-2.37a1.724 1.724 0 00-1.065-2.572c-1.756-.426-1.756-2.924 0-3.35a1.724 1.724 0 001.066-2.573c-.94-1.543.826-3.31 2.37-2.37.996.608 2.296.07 2.572-1.065z M15 12a3 3 0 11-6 0 3 3 0 016 0z"
							/>
						</svg>
					</Button>
				</a>
			</div>
		{/if}
	</div>
</header>