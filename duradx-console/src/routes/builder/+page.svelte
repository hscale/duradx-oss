<script lang="ts">
	import BuilderCanvas from '$builder/canvas/BuilderCanvas.svelte';
	import BuilderToolbar from '$builder/toolbar/BuilderToolbar.svelte';
	import NodePalette from '$builder/panels/NodePalette.svelte';
	import PropertyPanel from '$builder/panels/PropertyPanel.svelte';
	import WorkflowMetaPanel from '$builder/panels/WorkflowMetaPanel.svelte';
	import AIChatPanel from '$builder/panels/AIChatPanel.svelte';
	import { builderStore } from '$builder/store/builder-store.svelte';
	import { validationStore } from '$builder/store/validation-store.svelte';

	type SidebarTab = 'palette' | 'properties' | 'settings' | 'ai';
	let activeTab = $state<SidebarTab>('palette');

	// Auto-switch to properties when a node is selected
	$effect(() => {
		if (builderStore.selectedNode) {
			activeTab = 'properties';
		}
	});

	function handleExport(json: string) {
		console.log('Exported workflow:', json);
	}

	function handleSave(json: string) {
		console.log('Saved workflow:', json);
		// TODO: integrate with DuraDX API
	}
</script>

<svelte:head>
	<title>Workflow Builder — DuraDX</title>
</svelte:head>

<div class="builder-layout">
	<!-- Toolbar -->
	<BuilderToolbar onexport={handleExport} onsave={handleSave} />

	<div class="builder-main">
		<!-- Left Panel — Palette / Properties / Settings -->
		<aside class="builder-sidebar">
			<!-- Tab bar -->
			<div class="sidebar-tabs">
				<button
					class="sidebar-tab {activeTab === 'palette' ? 'tab-active' : ''}"
					onclick={() => activeTab = 'palette'}
				>
					<svg class="h-4 w-4" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
						<path d="M4 6a2 2 0 012-2h2a2 2 0 012 2v2a2 2 0 01-2 2H6a2 2 0 01-2-2V6zM14 6a2 2 0 012-2h2a2 2 0 012 2v2a2 2 0 01-2 2h-2a2 2 0 01-2-2V6zM4 16a2 2 0 012-2h2a2 2 0 012 2v2a2 2 0 01-2 2H6a2 2 0 01-2-2v-2zM14 16a2 2 0 012-2h2a2 2 0 012 2v2a2 2 0 01-2 2h-2a2 2 0 01-2-2v-2z" />
					</svg>
					<span>Steps</span>
				</button>
				<button
					class="sidebar-tab {activeTab === 'properties' ? 'tab-active' : ''}"
					onclick={() => activeTab = 'properties'}
				>
					<svg class="h-4 w-4" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
						<path d="M11 5H6a2 2 0 00-2 2v11a2 2 0 002 2h11a2 2 0 002-2v-5m-1.414-9.414a2 2 0 112.828 2.828L11.828 15H9v-2.828l8.586-8.586z" />
					</svg>
					<span>Properties</span>
				</button>
				<button
					class="sidebar-tab {activeTab === 'settings' ? 'tab-active' : ''}"
					onclick={() => activeTab = 'settings'}
				>
					<svg class="h-4 w-4" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
						<path d="M10.325 4.317c.426-1.756 2.924-1.756 3.35 0a1.724 1.724 0 002.573 1.066c1.543-.94 3.31.826 2.37 2.37a1.724 1.724 0 001.065 2.572c1.756.426 1.756 2.924 0 3.35a1.724 1.724 0 00-1.066 2.573c.94 1.543-.826 3.31-2.37 2.37a1.724 1.724 0 00-2.572 1.065c-.426 1.756-2.924 1.756-3.35 0a1.724 1.724 0 00-2.573-1.066c-1.543.94-3.31-.826-2.37-2.37a1.724 1.724 0 00-1.065-2.572c-1.756-.426-1.756-2.924 0-3.35a1.724 1.724 0 001.066-2.573c-.94-1.543.826-3.31 2.37-2.37.996.608 2.296.07 2.572-1.065z M15 12a3 3 0 11-6 0 3 3 0 016 0z" />
					</svg>
					<span>Settings</span>
				</button>
				<button
					class="sidebar-tab {activeTab === 'ai' ? 'tab-active' : ''}"
					onclick={() => activeTab = 'ai'}
				>
					<svg class="h-4 w-4" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
						<path d="M9.813 15.904L9 18.75l-.813-2.846a4.5 4.5 0 00-3.09-3.09L2.25 12l2.846-.813a4.5 4.5 0 003.09-3.09L9 5.25l.813 2.846a4.5 4.5 0 003.09 3.09L15.75 12l-2.846.813a4.5 4.5 0 00-3.09 3.09z" />
					</svg>
					<span>AI</span>
				</button>
			</div>

			<!-- Tab content -->
			<div class="sidebar-content">
				{#if activeTab === 'palette'}
					<NodePalette />
				{:else if activeTab === 'properties'}
					<PropertyPanel />
				{:else if activeTab === 'settings'}
					<WorkflowMetaPanel />
				{:else}
					<AIChatPanel />
				{/if}
			</div>
		</aside>

		<!-- Canvas -->
		<div class="builder-canvas">
			<BuilderCanvas />

			<!-- Empty state overlay -->
			{#if builderStore.nodes.length === 0}
				<div class="canvas-empty">
					<div class="empty-content">
						<div class="empty-icon">
							<svg class="h-16 w-16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1">
								<path d="M9 5H7a2 2 0 00-2 2v12a2 2 0 002 2h10a2 2 0 002-2V7a2 2 0 00-2-2h-2M9 5a2 2 0 002 2h2a2 2 0 002-2M9 5a2 2 0 012-2h2a2 2 0 012 2" />
							</svg>
						</div>
						<h3 class="empty-title">Build your workflow</h3>
						<p class="empty-desc">Drag steps from the palette on the left, or click a step type to add it to the canvas</p>
						<div class="empty-shortcuts">
							<kbd>Cmd+Z</kbd> Undo
							<kbd>Cmd+Shift+Z</kbd> Redo
							<kbd>Delete</kbd> Remove
							<kbd>Cmd+D</kbd> Duplicate
						</div>
					</div>
				</div>
			{/if}
		</div>
	</div>

	<!-- Validation issues bar -->
	{#if validationStore.issues.length > 0}
		<div class="validation-bar">
			<div class="validation-content">
				{#if validationStore.errors.length > 0}
					<span class="val-badge val-error">{validationStore.errors.length} error{validationStore.errors.length !== 1 ? 's' : ''}</span>
				{/if}
				{#if validationStore.warnings.length > 0}
					<span class="val-badge val-warning">{validationStore.warnings.length} warning{validationStore.warnings.length !== 1 ? 's' : ''}</span>
				{/if}
				<span class="val-summary">
					{validationStore.issues[0].message}
					{#if validationStore.issues.length > 1}
						<span class="val-more">+{validationStore.issues.length - 1} more</span>
					{/if}
				</span>
			</div>
		</div>
	{/if}
</div>

<style>
	.builder-layout {
		display: flex;
		flex-direction: column;
		height: calc(100vh - 0px);
		margin: -24px -16px;
		background: var(--color-bg-secondary);
		overflow: hidden;
	}

	.builder-main {
		display: flex;
		flex: 1;
		overflow: hidden;
	}

	/* Sidebar */
	.builder-sidebar {
		width: 320px;
		flex-shrink: 0;
		display: flex;
		flex-direction: column;
		background: rgba(255, 255, 255, 0.7);
		backdrop-filter: blur(16px);
		-webkit-backdrop-filter: blur(16px);
		border-right: 1px solid var(--color-border);
		overflow: hidden;
	}

	:global(.dark) .builder-sidebar {
		background: rgba(15, 23, 42, 0.7);
	}

	.sidebar-tabs {
		display: flex;
		border-bottom: 1px solid var(--color-border);
		padding: 0 8px;
	}

	.sidebar-tab {
		display: flex;
		align-items: center;
		gap: 5px;
		padding: 10px 12px;
		border: none;
		background: transparent;
		color: var(--color-text-muted);
		font-size: 12px;
		font-weight: 500;
		cursor: pointer;
		border-bottom: 2px solid transparent;
		transition: all 150ms;
		white-space: nowrap;
	}

	.sidebar-tab:hover {
		color: var(--color-text-primary);
	}

	.tab-active {
		color: var(--duradx-primary);
		border-bottom-color: var(--duradx-primary);
	}

	:global(.dark) .tab-active {
		color: #a78bfa;
		border-bottom-color: #a78bfa;
	}

	.sidebar-content {
		flex: 1;
		overflow: hidden;
	}

	/* Canvas */
	.builder-canvas {
		flex: 1;
		position: relative;
		overflow: hidden;
	}

	/* Empty state */
	.canvas-empty {
		position: absolute;
		inset: 0;
		display: flex;
		align-items: center;
		justify-content: center;
		pointer-events: none;
		z-index: 1;
	}

	.empty-content {
		text-align: center;
		padding: 48px;
	}

	.empty-icon {
		display: inline-flex;
		color: var(--color-text-muted);
		opacity: 0.3;
		margin-bottom: 16px;
	}

	.empty-title {
		font-size: 20px;
		font-weight: 600;
		color: var(--color-text-secondary);
		margin-bottom: 8px;
	}

	.empty-desc {
		font-size: 14px;
		color: var(--color-text-muted);
		max-width: 320px;
		margin: 0 auto 20px;
		line-height: 1.5;
	}

	.empty-shortcuts {
		display: flex;
		flex-wrap: wrap;
		justify-content: center;
		gap: 12px;
		font-size: 11px;
		color: var(--color-text-muted);
	}

	.empty-shortcuts :global(kbd) {
		display: inline-block;
		padding: 2px 6px;
		border-radius: 4px;
		border: 1px solid var(--color-border);
		background: var(--color-bg-primary);
		font-family: var(--duradx-font-code);
		font-size: 10px;
		margin-right: 2px;
	}

	/* Validation bar */
	.validation-bar {
		border-top: 1px solid var(--color-border);
		padding: 8px 16px;
		background: rgba(255, 255, 255, 0.8);
		backdrop-filter: blur(12px);
		-webkit-backdrop-filter: blur(12px);
	}

	:global(.dark) .validation-bar {
		background: rgba(15, 23, 42, 0.8);
	}

	.validation-content {
		display: flex;
		align-items: center;
		gap: 8px;
		font-size: 12px;
	}

	.val-badge {
		display: inline-flex;
		align-items: center;
		padding: 2px 8px;
		border-radius: 6px;
		font-weight: 600;
		font-size: 11px;
		white-space: nowrap;
	}

	.val-error {
		background: rgba(239, 68, 68, 0.1);
		color: #dc2626;
	}

	:global(.dark) .val-error {
		color: #f87171;
	}

	.val-warning {
		background: rgba(245, 158, 11, 0.1);
		color: #d97706;
	}

	:global(.dark) .val-warning {
		color: #fbbf24;
	}

	.val-summary {
		color: var(--color-text-secondary);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.val-more {
		color: var(--color-text-muted);
		margin-left: 4px;
	}
</style>
