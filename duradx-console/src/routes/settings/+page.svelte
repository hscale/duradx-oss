<script lang="ts">
	import { browser } from '$app/environment';
	import { settingsStore } from '$stores/settings.svelte';
	import { healthStore } from '$stores/health.svelte';
	import Card from '$holocene/Card.svelte';
	import Button from '$holocene/Button.svelte';
	import Badge from '$holocene/Badge.svelte';
	import { api } from '$api/client';

	type Theme = 'system' | 'light' | 'dark';

	const themeOptions: { value: Theme; label: string }[] = [
		{ value: 'system', label: 'System' },
		{ value: 'light', label: 'Light' },
		{ value: 'dark', label: 'Dark' }
	];

	const pageSizeOptions = [
		{ value: 10, label: '10 items' },
		{ value: 25, label: '25 items' },
		{ value: 50, label: '50 items' },
		{ value: 100, label: '100 items' }
	];

	let localApiEndpoint = $state(settingsStore.settings.apiEndpoint);
	let saveSuccess = $state(false);
	let serverVersion = $state<string | null>(null);
	let serverExecutor = $state<string | null>(null);

	// Fetch server info
	$effect(() => {
		if (!browser) return;
		api.get<{ application_version?: string; executor_id?: string }>('/duradx-healthz')
			.then((data) => {
				serverVersion = data.application_version ?? null;
				serverExecutor = data.executor_id ?? null;
			})
			.catch(() => {});
	});

	function handleThemeChange(event: Event): void {
		const target = event.target as HTMLSelectElement;
		settingsStore.setTheme(target.value as Theme);
	}

	function handlePageSizeChange(event: Event): void {
		const target = event.target as HTMLSelectElement;
		settingsStore.setPageSize(parseInt(target.value, 10));
	}

	function handleApiEndpointSave(): void {
		settingsStore.setApiEndpoint(localApiEndpoint);
		saveSuccess = true;
		setTimeout(() => { saveSuccess = false; }, 2000);
	}

	function handleReset(): void {
		if (confirm('Reset all settings to defaults?')) {
			settingsStore.reset();
			localApiEndpoint = settingsStore.settings.apiEndpoint;
		}
	}
</script>

<svelte:head>
	<title>Settings - DuraDX Console</title>
</svelte:head>

<div class="space-y-6">
	<div>
		<h1 class="text-2xl font-bold text-gray-900 dark:text-white">Settings</h1>
		<p class="mt-1 text-sm text-gray-500 dark:text-gray-400">Configure your DuraDX Console preferences</p>
	</div>

	<!-- Appearance -->
	<Card>
		{#snippet header()}
			<h2 class="text-lg font-semibold text-gray-900 dark:text-white">Appearance</h2>
		{/snippet}

		<div>
			<label for="theme" class="block text-sm font-medium text-gray-700 dark:text-gray-300">Theme</label>
			<select
				id="theme"
				class="mt-1 block w-full rounded-md border border-gray-300 bg-white px-3 py-2 text-sm focus:border-violet-500 focus:outline-none focus:ring-1 focus:ring-violet-500 dark:border-gray-600 dark:bg-gray-800 dark:text-white"
				value={settingsStore.settings.theme}
				onchange={handleThemeChange}
			>
				{#each themeOptions as option}
					<option value={option.value}>{option.label}</option>
				{/each}
			</select>
			<p class="mt-1 text-xs text-gray-500 dark:text-gray-400">Choose your preferred color scheme</p>
		</div>
	</Card>

	<!-- Data Display -->
	<Card>
		{#snippet header()}
			<h2 class="text-lg font-semibold text-gray-900 dark:text-white">Data Display</h2>
		{/snippet}

		<div>
			<label for="pageSize" class="block text-sm font-medium text-gray-700 dark:text-gray-300">Page Size</label>
			<select
				id="pageSize"
				class="mt-1 block w-full rounded-md border border-gray-300 bg-white px-3 py-2 text-sm focus:border-violet-500 focus:outline-none focus:ring-1 focus:ring-violet-500 dark:border-gray-600 dark:bg-gray-800 dark:text-white"
				value={settingsStore.settings.pageSize}
				onchange={handlePageSizeChange}
			>
				{#each pageSizeOptions as option}
					<option value={option.value}>{option.label}</option>
				{/each}
			</select>
			<p class="mt-1 text-xs text-gray-500 dark:text-gray-400">Number of items to show per page</p>
		</div>
	</Card>

	<!-- API Configuration -->
	<Card>
		{#snippet header()}
			<div class="flex items-center justify-between">
				<h2 class="text-lg font-semibold text-gray-900 dark:text-white">API Configuration</h2>
				<Badge variant={healthStore.isConnected ? 'success' : 'error'} size="sm">
					{healthStore.isConnected ? 'Connected' : 'Disconnected'}
				</Badge>
			</div>
		{/snippet}

		<div>
			<label for="apiEndpoint" class="block text-sm font-medium text-gray-700 dark:text-gray-300">API Endpoint</label>
			<div class="mt-1 flex gap-2">
				<input
					id="apiEndpoint"
					type="url"
					class="block flex-1 rounded-md border border-gray-300 bg-white px-3 py-2 text-sm focus:border-violet-500 focus:outline-none focus:ring-1 focus:ring-violet-500 dark:border-gray-600 dark:bg-gray-800 dark:text-white"
					bind:value={localApiEndpoint}
					placeholder="http://localhost:3001"
					onkeydown={(e) => { if (e.key === 'Enter') handleApiEndpointSave(); }}
				/>
				<Button variant="secondary" size="sm" onclick={handleApiEndpointSave}>
					{saveSuccess ? 'Saved!' : 'Save'}
				</Button>
			</div>
			<p class="mt-1 text-xs text-gray-500 dark:text-gray-400">DuraDX admin server endpoint URL</p>
		</div>
	</Card>

	<!-- About -->
	<Card>
		{#snippet header()}
			<h2 class="text-lg font-semibold text-gray-900 dark:text-white">About</h2>
		{/snippet}

		<dl class="space-y-3 text-sm">
			<div class="flex items-center justify-between">
				<dt class="text-gray-500 dark:text-gray-400">Console</dt>
				<dd class="font-medium text-gray-900 dark:text-white">DuraDX Console v0.2</dd>
			</div>
			{#if serverExecutor}
				<div class="flex items-center justify-between">
					<dt class="text-gray-500 dark:text-gray-400">Executor</dt>
					<dd class="font-mono text-xs text-gray-900 dark:text-white">{serverExecutor}</dd>
				</div>
			{/if}
			{#if serverVersion}
				<div class="flex items-center justify-between">
					<dt class="text-gray-500 dark:text-gray-400">Server Version</dt>
					<dd class="font-mono text-xs text-gray-900 dark:text-white" title={serverVersion}>
						{serverVersion.length > 16 ? serverVersion.slice(0, 16) + '...' : serverVersion}
					</dd>
				</div>
			{/if}
			<div class="flex items-center justify-between">
				<dt class="text-gray-500 dark:text-gray-400">Documentation</dt>
				<dd>
					<a href="https://github.com/duradx-oss/duradx" target="_blank" rel="noopener" class="text-violet-600 hover:underline dark:text-violet-400">
						GitHub
					</a>
				</dd>
			</div>
		</dl>
	</Card>

	<!-- Actions -->
	<div class="flex justify-end">
		<Button variant="danger" size="sm" onclick={handleReset}>Reset to Defaults</Button>
	</div>
</div>
