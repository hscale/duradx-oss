<script lang="ts">
	import { builderStore } from '../store/builder-store.svelte';
	import { validationStore } from '../store/validation-store.svelte';
	import { STEP_TYPE_REGISTRY } from '../constants';
	import ActivityEditor from '../editors/ActivityEditor.svelte';
	import HttpCallEditor from '../editors/HttpCallEditor.svelte';
	import ConditionEditor from '../editors/ConditionEditor.svelte';
	import ParallelEditor from '../editors/ParallelEditor.svelte';
	import LoopEditor from '../editors/LoopEditor.svelte';
	import WaitEditor from '../editors/WaitEditor.svelte';
	import SignalEditor from '../editors/SignalEditor.svelte';
	import ChildWorkflowEditor from '../editors/ChildWorkflowEditor.svelte';
	import TransformEditor from '../editors/TransformEditor.svelte';
	import NotifyEditor from '../editors/NotifyEditor.svelte';
	import GenericEditor from '../editors/GenericEditor.svelte';

	const node = $derived(builderStore.selectedNode);
	const info = $derived(node ? STEP_TYPE_REGISTRY[node.type] : null);
	const nodeIssues = $derived(node ? validationStore.getIssuesForNode(node.id) : []);
	const cfg = $derived((node?.config ?? {}) as any);

	function handleLabelChange(e: Event) {
		if (!node) return;
		builderStore.updateNode(node.id, { label: (e.target as HTMLInputElement).value });
	}

	function handleDescriptionChange(e: Event) {
		if (!node) return;
		builderStore.updateNode(node.id, { description: (e.target as HTMLTextAreaElement).value });
	}

	function handleConfigChange(config: any) {
		if (!node) return;
		builderStore.updateNode(node.id, { config });
	}

	function handleDelete() {
		if (!node) return;
		builderStore.deleteNode(node.id);
	}

	function handleDuplicate() {
		if (!node) return;
		builderStore.duplicateNode(node.id);
	}
</script>

<div class="property-panel">
	{#if node && info}
		<!-- Header -->
		<div class="panel-header">
			<div class="header-icon" style="background: {info.colorHex}15; color: {info.colorHex};">
				<svg class="h-5 w-5" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
					<path d={info.icon} />
				</svg>
			</div>
			<div class="header-text">
				<div class="header-type">{info.label}</div>
				<div class="header-id">{node.id}</div>
			</div>
			<div class="header-actions">
				<button class="action-btn" onclick={handleDuplicate} title="Duplicate">
					<svg class="h-4 w-4" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
						<path d="M8 16H6a2 2 0 01-2-2V6a2 2 0 012-2h8a2 2 0 012 2v2m-6 12h8a2 2 0 002-2v-8a2 2 0 00-2-2h-8a2 2 0 00-2 2v8a2 2 0 002 2z" />
					</svg>
				</button>
				<button class="action-btn action-btn-danger" onclick={handleDelete} title="Delete">
					<svg class="h-4 w-4" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
						<path d="M19 7l-.867 12.142A2 2 0 0116.138 21H7.862a2 2 0 01-1.995-1.858L5 7m5 4v6m4-6v6m1-10V4a1 1 0 00-1-1h-4a1 1 0 00-1 1v3M4 7h16" />
					</svg>
				</button>
			</div>
		</div>

		<!-- Validation Issues -->
		{#if nodeIssues.length > 0}
			<div class="panel-issues">
				{#each nodeIssues as issue}
					<div class="issue-item issue-{issue.severity}">
						<svg class="h-3.5 w-3.5 flex-shrink-0" viewBox="0 0 24 24" fill="currentColor">
							{#if issue.severity === 'error'}
								<path d="M12 2C6.48 2 2 6.48 2 12s4.48 10 10 10 10-4.48 10-10S17.52 2 12 2zm-2 15l-5-5 1.41-1.41L10 14.17l7.59-7.59L19 8l-9 9z" />
							{:else}
								<path d="M1 21h22L12 2 1 21zm12-3h-2v-2h2v2zm0-4h-2v-4h2v4z" />
							{/if}
						</svg>
						<span class="issue-text">{issue.message}</span>
					</div>
				{/each}
			</div>
		{/if}

		<!-- Common fields -->
		<div class="panel-section">
			<label class="field-label">Label</label>
			<input
				type="text"
				value={node.label}
				oninput={handleLabelChange}
				class="field-input"
				placeholder="Step label"
			/>
		</div>

		<div class="panel-section">
			<label class="field-label">Description</label>
			<textarea
				value={node.description || ''}
				oninput={handleDescriptionChange}
				class="field-textarea"
				placeholder="Optional description"
				rows="2"
			></textarea>
		</div>

		<!-- Type-specific editor -->
		<div class="panel-section">
			<label class="field-label">Configuration</label>
			<div class="editor-wrapper">
				{#if node.type === 'activity'}
					<ActivityEditor config={cfg} onchange={handleConfigChange} />
				{:else if node.type === 'httpCall'}
					<HttpCallEditor config={cfg} onchange={handleConfigChange} />
				{:else if node.type === 'condition'}
					<ConditionEditor config={cfg} onchange={handleConfigChange} />
				{:else if node.type === 'parallel'}
					<ParallelEditor config={cfg} onchange={handleConfigChange} />
				{:else if node.type === 'loop'}
					<LoopEditor config={cfg} onchange={handleConfigChange} />
				{:else if node.type === 'wait'}
					<WaitEditor config={cfg} onchange={handleConfigChange} />
				{:else if node.type === 'signal'}
					<SignalEditor config={cfg} onchange={handleConfigChange} />
				{:else if node.type === 'childWorkflow'}
					<ChildWorkflowEditor config={cfg} onchange={handleConfigChange} />
				{:else if node.type === 'transform'}
					<TransformEditor config={cfg} onchange={handleConfigChange} />
				{:else if node.type === 'notify'}
					<NotifyEditor config={cfg} onchange={handleConfigChange} />
				{:else}
					<GenericEditor config={cfg} onchange={handleConfigChange} />
				{/if}
			</div>
		</div>
	{:else}
		<div class="panel-empty">
			<svg class="h-12 w-12 text-gray-300 dark:text-gray-600" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5">
				<path d="M15 15l-2 5L9 9l11 4-5 2zm0 0l5 5M7.188 2.239l.777 2.897M5.136 7.965l-2.898-.777M13.95 4.05l-2.122 2.122m-5.657 5.656l-2.12 2.122" />
			</svg>
			<p class="empty-title">No step selected</p>
			<p class="empty-desc">Click a step on the canvas or drag one from the palette</p>
		</div>
	{/if}
</div>

<style>
	.property-panel {
		display: flex;
		flex-direction: column;
		height: 100%;
		overflow-y: auto;
	}

	.panel-header {
		display: flex;
		align-items: center;
		gap: 10px;
		padding: 14px 16px;
		border-bottom: 1px solid var(--color-border);
	}

	.header-icon {
		flex-shrink: 0;
		width: 36px;
		height: 36px;
		border-radius: 10px;
		display: flex;
		align-items: center;
		justify-content: center;
	}

	.header-text {
		flex: 1;
		min-width: 0;
	}

	.header-type {
		font-size: 14px;
		font-weight: 600;
		color: var(--color-text-primary);
	}

	.header-id {
		font-size: 11px;
		color: var(--color-text-muted);
		font-family: var(--duradx-font-code);
	}

	.header-actions {
		display: flex;
		gap: 4px;
	}

	.action-btn {
		padding: 6px;
		border-radius: 8px;
		border: none;
		background: transparent;
		color: var(--color-text-secondary);
		cursor: pointer;
		transition: all 150ms;
	}

	.action-btn:hover {
		background: var(--color-bg-tertiary);
		color: var(--color-text-primary);
	}

	.action-btn-danger:hover {
		background: rgba(239, 68, 68, 0.1);
		color: #ef4444;
	}

	.panel-issues {
		padding: 8px 12px;
		display: flex;
		flex-direction: column;
		gap: 4px;
	}

	.issue-item {
		display: flex;
		align-items: flex-start;
		gap: 6px;
		padding: 6px 8px;
		border-radius: 8px;
		font-size: 12px;
	}

	.issue-error {
		background: rgba(239, 68, 68, 0.08);
		color: #dc2626;
	}

	:global(.dark) .issue-error {
		color: #f87171;
	}

	.issue-warning {
		background: rgba(245, 158, 11, 0.08);
		color: #d97706;
	}

	:global(.dark) .issue-warning {
		color: #fbbf24;
	}

	.issue-text {
		flex: 1;
		line-height: 1.3;
	}

	.panel-section {
		padding: 12px 16px;
		border-bottom: 1px solid var(--color-border);
	}

	.field-label {
		display: block;
		font-size: 11px;
		font-weight: 600;
		text-transform: uppercase;
		letter-spacing: 0.05em;
		color: var(--color-text-muted);
		margin-bottom: 6px;
	}

	.field-input {
		width: 100%;
		padding: 8px 12px;
		border-radius: 10px;
		border: 1px solid var(--color-border);
		background: var(--color-bg-primary);
		color: var(--color-text-primary);
		font-size: 13px;
		outline: none;
		transition: border-color 200ms;
	}

	.field-input:focus {
		border-color: var(--duradx-primary);
	}

	.field-textarea {
		width: 100%;
		padding: 8px 12px;
		border-radius: 10px;
		border: 1px solid var(--color-border);
		background: var(--color-bg-primary);
		color: var(--color-text-primary);
		font-size: 13px;
		outline: none;
		resize: vertical;
		transition: border-color 200ms;
	}

	.field-textarea:focus {
		border-color: var(--duradx-primary);
	}

	.editor-wrapper {
		margin-top: 4px;
	}

	.panel-empty {
		display: flex;
		flex-direction: column;
		align-items: center;
		justify-content: center;
		padding: 48px 24px;
		text-align: center;
	}

	.empty-title {
		font-size: 14px;
		font-weight: 600;
		color: var(--color-text-secondary);
		margin-top: 12px;
	}

	.empty-desc {
		font-size: 12px;
		color: var(--color-text-muted);
		margin-top: 4px;
	}
</style>
