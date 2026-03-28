<script lang="ts">
	import { builderStore } from '../store/builder-store.svelte';
	import { historyStore } from '../store/history-store.svelte';
	import { validationStore } from '../store/validation-store.svelte';
	import { serializeToJson } from '../serialization/serializer';

	interface Props {
		onexport?: (json: string) => void;
		onimport?: () => void;
		onsave?: (json: string) => void;
	}

	const { onexport, onimport, onsave }: Props = $props();

	let showExportModal = $state(false);
	let exportJson = $state('');

	function handleValidate() {
		validationStore.validate(builderStore.nodes, builderStore.edges, builderStore.workflow);
	}

	function handleExport() {
		const json = serializeToJson(builderStore.state);
		exportJson = json;
		showExportModal = true;
		onexport?.(json);
	}

	function handleSave() {
		handleValidate();
		if (!validationStore.isValid) return;
		const json = serializeToJson(builderStore.state);
		onsave?.(json);
	}

	function handleCopyExport() {
		navigator.clipboard.writeText(exportJson);
	}

	function handleNew() {
		builderStore.reset();
		validationStore.clear();
	}

	function handleDownload() {
		const json = serializeToJson(builderStore.state);
		const blob = new Blob([json], { type: 'application/json' });
		const url = URL.createObjectURL(blob);
		const a = document.createElement('a');
		a.href = url;
		a.download = `${builderStore.workflow.name.replace(/\s+/g, '-').toLowerCase()}.json`;
		a.click();
		URL.revokeObjectURL(url);
	}

	function handleFileImport() {
		const input = document.createElement('input');
		input.type = 'file';
		input.accept = '.json';
		input.onchange = async (e) => {
			const file = (e.target as HTMLInputElement).files?.[0];
			if (!file) return;
			const text = await file.text();
			try {
				const { deserializeFromJson } = await import('../serialization/deserializer');
				const state = deserializeFromJson(text);
				builderStore.loadState(state);
				validationStore.clear();
			} catch (err) {
				console.error('Import failed:', err);
			}
		};
		input.click();
		onimport?.();
	}
</script>

<div class="builder-toolbar">
	<!-- Left: File operations -->
	<div class="toolbar-group">
		<button class="toolbar-btn" onclick={handleNew} title="New workflow">
			<svg class="h-4 w-4" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
				<path d="M12 4v16m8-8H4" />
			</svg>
			<span class="btn-label">New</span>
		</button>

		<button class="toolbar-btn" onclick={handleFileImport} title="Import JSON">
			<svg class="h-4 w-4" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
				<path d="M4 16v1a3 3 0 003 3h10a3 3 0 003-3v-1m-4-8l-4-4m0 0L8 8m4-4v12" />
			</svg>
			<span class="btn-label">Import</span>
		</button>

		<div class="toolbar-divider"></div>

		<button class="toolbar-btn" onclick={handleExport} title="Export JSON">
			<svg class="h-4 w-4" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
				<path d="M4 16v1a3 3 0 003 3h10a3 3 0 003-3v-1m-4-4l-4 4m0 0l-4-4m4 4V4" />
			</svg>
			<span class="btn-label">Export</span>
		</button>

		<button class="toolbar-btn" onclick={handleDownload} title="Download JSON file">
			<svg class="h-4 w-4" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
				<path d="M12 10v6m0 0l-3-3m3 3l3-3M3 17V7a2 2 0 012-2h6l2 2h6a2 2 0 012 2v8a2 2 0 01-2 2H5a2 2 0 01-2-2z" />
			</svg>
		</button>
	</div>

	<!-- Center: Undo/Redo + Mode -->
	<div class="toolbar-group">
		<button
			class="toolbar-btn"
			onclick={() => builderStore.undo()}
			disabled={!historyStore.canUndo}
			title="Undo {historyStore.undoLabel}"
		>
			<svg class="h-4 w-4" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
				<path d="M3 10h10a8 8 0 018 8v2M3 10l6 6m-6-6l6-6" />
			</svg>
		</button>
		<button
			class="toolbar-btn"
			onclick={() => builderStore.redo()}
			disabled={!historyStore.canRedo}
			title="Redo {historyStore.redoLabel}"
		>
			<svg class="h-4 w-4" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
				<path d="M21 10H11a8 8 0 00-8 8v2m18-10l-6 6m6-6l-6-6" />
			</svg>
		</button>

		<div class="toolbar-divider"></div>

		<!-- Mode switcher -->
		<div class="mode-group">
			<button
				class="mode-btn {builderStore.mode === 'select' ? 'mode-active' : ''}"
				onclick={() => builderStore.setMode('select')}
				title="Select mode (V)"
			>
				<svg class="h-4 w-4" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
					<path d="M15 15l-2 5L9 9l11 4-5 2zm0 0l5 5" />
				</svg>
			</button>
			<button
				class="mode-btn {builderStore.mode === 'connect' ? 'mode-active' : ''}"
				onclick={() => builderStore.setMode('connect')}
				title="Connect mode (C)"
			>
				<svg class="h-4 w-4" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
					<path d="M13.828 10.172a4 4 0 00-5.656 0l-4 4a4 4 0 105.656 5.656l1.102-1.101m-.758-4.899a4 4 0 005.656 0l4-4a4 4 0 00-5.656-5.656l-1.1 1.1" />
				</svg>
			</button>
			<button
				class="mode-btn {builderStore.mode === 'pan' ? 'mode-active' : ''}"
				onclick={() => builderStore.setMode('pan')}
				title="Pan mode (H)"
			>
				<svg class="h-4 w-4" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
					<path d="M7 11.5V14m0-2.5v-6a1.5 1.5 0 113 0m-3 6a1.5 1.5 0 00-3 0v2a7.5 7.5 0 0015 0v-5a1.5 1.5 0 00-3 0m-6-3V11m0-5.5v-1a1.5 1.5 0 013 0v1m0 0V11m0-5.5a1.5 1.5 0 013 0v3m0 0V11" />
				</svg>
			</button>
		</div>
	</div>

	<!-- Right: Validate + Save -->
	<div class="toolbar-group">
		<button class="toolbar-btn" onclick={handleValidate} title="Validate workflow">
			<svg class="h-4 w-4" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
				<path d="M9 12l2 2 4-4m6 2a9 9 0 11-18 0 9 9 0 0118 0z" />
			</svg>
			<span class="btn-label">Validate</span>
		</button>

		{#if validationStore.errors.length > 0}
			<span class="error-badge">{validationStore.errors.length}</span>
		{:else if validationStore.warnings.length > 0}
			<span class="warning-badge">{validationStore.warnings.length}</span>
		{/if}

		<div class="toolbar-divider"></div>

		<button
			class="toolbar-btn toolbar-btn-primary"
			onclick={handleSave}
			title="Save workflow"
		>
			<svg class="h-4 w-4" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
				<path d="M8 7H5a2 2 0 00-2 2v9a2 2 0 002 2h14a2 2 0 002-2V9a2 2 0 00-2-2h-3m-1 4l-3 3m0 0l-3-3m3 3V4" />
			</svg>
			<span class="btn-label">Save</span>
		</button>

		{#if builderStore.isDirty}
			<span class="dirty-indicator" title="Unsaved changes"></span>
		{/if}
	</div>
</div>

<!-- Export Modal -->
{#if showExportModal}
	<!-- svelte-ignore a11y_no_static_element_interactions -->
	<div class="export-overlay" onclick={() => showExportModal = false} onkeydown={(e) => e.key === 'Escape' && (showExportModal = false)}>
		<!-- svelte-ignore a11y_no_static_element_interactions -->
		<div class="export-modal" onclick={(e) => e.stopPropagation()}>
			<div class="export-header">
				<span class="export-title">Export Workflow</span>
				<button class="close-btn" onclick={() => showExportModal = false}>
					<svg class="h-4 w-4" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
						<path d="M6 18L18 6M6 6l12 12" />
					</svg>
				</button>
			</div>
			<pre class="export-code">{exportJson}</pre>
			<div class="export-actions">
				<button class="toolbar-btn" onclick={handleCopyExport}>Copy to clipboard</button>
				<button class="toolbar-btn" onclick={handleDownload}>Download file</button>
			</div>
		</div>
	</div>
{/if}

<style>
	.builder-toolbar {
		display: flex;
		align-items: center;
		justify-content: space-between;
		padding: 8px 16px;
		background: rgba(255, 255, 255, 0.8);
		backdrop-filter: blur(16px);
		-webkit-backdrop-filter: blur(16px);
		border-bottom: 1px solid var(--color-border);
		gap: 12px;
		min-height: 48px;
	}

	:global(.dark) .builder-toolbar {
		background: rgba(15, 23, 42, 0.8);
	}

	.toolbar-group {
		display: flex;
		align-items: center;
		gap: 4px;
	}

	.toolbar-btn {
		display: flex;
		align-items: center;
		gap: 5px;
		padding: 6px 10px;
		border-radius: 8px;
		border: none;
		background: transparent;
		color: var(--color-text-secondary);
		font-size: 12px;
		font-weight: 500;
		cursor: pointer;
		transition: all 150ms;
		white-space: nowrap;
	}

	.toolbar-btn:hover:not(:disabled) {
		background: var(--color-bg-tertiary);
		color: var(--color-text-primary);
	}

	.toolbar-btn:disabled {
		opacity: 0.35;
		cursor: not-allowed;
	}

	.toolbar-btn-primary {
		background: var(--duradx-primary);
		color: white;
	}

	.toolbar-btn-primary:hover:not(:disabled) {
		background: var(--duradx-primary-dark, #5b21b6);
		color: white;
	}

	.btn-label {
		display: none;
	}

	@media (min-width: 768px) {
		.btn-label { display: inline; }
	}

	.toolbar-divider {
		width: 1px;
		height: 20px;
		background: var(--color-border);
		margin: 0 4px;
	}

	.mode-group {
		display: flex;
		background: var(--color-bg-tertiary);
		border-radius: 8px;
		padding: 2px;
		gap: 2px;
	}

	.mode-btn {
		display: flex;
		align-items: center;
		justify-content: center;
		padding: 5px 8px;
		border-radius: 6px;
		border: none;
		background: transparent;
		color: var(--color-text-muted);
		cursor: pointer;
		transition: all 150ms;
	}

	.mode-btn:hover {
		color: var(--color-text-primary);
	}

	.mode-active {
		background: var(--color-bg-primary);
		color: var(--duradx-primary);
		box-shadow: 0 1px 3px rgba(0, 0, 0, 0.06);
	}

	.error-badge {
		display: inline-flex;
		align-items: center;
		justify-content: center;
		min-width: 18px;
		height: 18px;
		padding: 0 5px;
		border-radius: 9px;
		background: #ef4444;
		color: white;
		font-size: 10px;
		font-weight: 600;
	}

	.warning-badge {
		display: inline-flex;
		align-items: center;
		justify-content: center;
		min-width: 18px;
		height: 18px;
		padding: 0 5px;
		border-radius: 9px;
		background: #f59e0b;
		color: white;
		font-size: 10px;
		font-weight: 600;
	}

	.dirty-indicator {
		width: 8px;
		height: 8px;
		border-radius: 50%;
		background: #f59e0b;
		flex-shrink: 0;
	}

	/* Export Modal */
	.export-overlay {
		position: fixed;
		inset: 0;
		z-index: 50;
		display: flex;
		align-items: center;
		justify-content: center;
		background: rgba(0, 0, 0, 0.4);
		backdrop-filter: blur(4px);
	}

	.export-modal {
		width: 90%;
		max-width: 640px;
		max-height: 80vh;
		background: var(--color-bg-primary);
		border-radius: 16px;
		border: 1px solid var(--color-border);
		box-shadow: 0 20px 40px rgba(0, 0, 0, 0.15);
		display: flex;
		flex-direction: column;
		overflow: hidden;
	}

	.export-header {
		display: flex;
		align-items: center;
		justify-content: space-between;
		padding: 14px 16px;
		border-bottom: 1px solid var(--color-border);
	}

	.export-title {
		font-size: 14px;
		font-weight: 600;
		color: var(--color-text-primary);
	}

	.close-btn {
		padding: 4px;
		border-radius: 6px;
		border: none;
		background: transparent;
		color: var(--color-text-muted);
		cursor: pointer;
	}

	.close-btn:hover {
		background: var(--color-bg-tertiary);
	}

	.export-code {
		flex: 1;
		padding: 16px;
		overflow: auto;
		font-family: var(--duradx-font-code);
		font-size: 12px;
		line-height: 1.5;
		color: var(--color-text-primary);
		white-space: pre-wrap;
		word-break: break-all;
	}

	.export-actions {
		display: flex;
		gap: 8px;
		padding: 12px 16px;
		border-top: 1px solid var(--color-border);
		justify-content: flex-end;
	}
</style>
