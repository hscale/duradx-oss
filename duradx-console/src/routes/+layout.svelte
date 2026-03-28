<script lang="ts">
	import '../app.css';
	import { browser } from '$app/environment';
	import Sidebar from '$components/layout/Sidebar.svelte';
	import ToastContainer from '$components/layout/ToastContainer.svelte';
	import CommandPalette from '$components/common/CommandPalette.svelte';
	import { settingsStore } from '$stores/settings.svelte';
	import { healthStore } from '$stores/health.svelte';
	import { api } from '$api/client';

	let { children } = $props();

	let sidebarCollapsed = $state(false);
	let commandPaletteOpen = $state(false);

	function handleGlobalKeydown(e: KeyboardEvent): void {
		if ((e.metaKey || e.ctrlKey) && e.key === 'k') {
			e.preventDefault();
			commandPaletteOpen = true;
		}
	}



	// Sync API base URL from settings (runs reactively when apiEndpoint changes)
	$effect(() => {
		if (!browser) return;
		const endpoint = settingsStore.apiEndpoint;
		if (endpoint) {
			api.setBaseUrl(endpoint);
		}
	});

	// Start health polling on mount
	$effect(() => {
		if (!browser) return;
		healthStore.startPolling(30000);
		return () => {
			healthStore.stopPolling();
		};
	});

	function handleSidebarCollapse(collapsed: boolean): void {
		sidebarCollapsed = collapsed;
	}
</script>

<svelte:window onkeydown={handleGlobalKeydown} />

<svelte:head>
	<link rel="icon" href="/favicon.png" />
	<title>DuraDX Console</title>
</svelte:head>

<div class="min-h-screen bg-gray-50 dark:bg-gray-900">
	<!-- Sidebar -->
	<Sidebar collapsed={sidebarCollapsed} oncollapse={handleSidebarCollapse} />

	<!-- Main Content -->
	<main
		class="min-h-screen transition-all duration-200 {sidebarCollapsed ? 'ml-16' : 'ml-64'}"
	>
		<div class="px-4 py-6 sm:px-6 lg:px-8">
			{@render children()}
		</div>
	</main>

	<!-- Toast Notifications -->
	<ToastContainer />

	<!-- Command Palette -->
	<CommandPalette open={commandPaletteOpen} onclose={() => (commandPaletteOpen = false)} />
</div>