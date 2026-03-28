<script lang="ts">
	import type { ConditionConfig } from '../types';
	import { builderStore } from '../store/builder-store.svelte';

	interface Props {
		config: ConditionConfig;
		onchange: (config: ConditionConfig) => void;
	}

	const { config, onchange }: Props = $props();

	// Get available nodes for branch targets
	const availableNodes = $derived(
		builderStore.nodes.filter((n) => n.id !== builderStore.state.selectedNodeId)
	);

	function update(field: keyof ConditionConfig, value: unknown) {
		onchange({ ...config, [field]: value });
	}
</script>

<div class="editor-fields">
	<div class="editor-field">
		<label class="editor-label">Expression</label>
		<textarea
			value={config.expression}
			oninput={(e) => update('expression', (e.target as HTMLTextAreaElement).value)}
			class="editor-textarea"
			rows="3"
			placeholder="e.g. result.status === 'approved'"
		></textarea>
		<span class="editor-hint">JavaScript expression → true/false</span>
	</div>

	<div class="branch-info">
		<div class="branch-row">
			<span class="branch-dot branch-dot-true"></span>
			<span class="branch-text">True branch</span>
			<span class="branch-hint">Connect from green handle (left)</span>
		</div>
		<div class="branch-row">
			<span class="branch-dot branch-dot-false"></span>
			<span class="branch-text">False branch</span>
			<span class="branch-hint">Connect from red handle (right)</span>
		</div>
	</div>
</div>

<style>
	.editor-fields { display: flex; flex-direction: column; gap: 10px; }
	.editor-field { display: flex; flex-direction: column; gap: 4px; }
	.editor-label { font-size: 12px; color: var(--color-text-secondary); }
	.editor-textarea {
		width: 100%; padding: 7px 10px; border-radius: 8px;
		border: 1px solid var(--color-border); background: var(--color-bg-primary);
		color: var(--color-text-primary); font-size: 12px;
		font-family: var(--duradx-font-code); outline: none; resize: vertical;
	}
	.editor-textarea:focus { border-color: var(--duradx-primary); }
	.editor-hint { font-size: 11px; color: var(--color-text-muted); }

	.branch-info {
		display: flex;
		flex-direction: column;
		gap: 6px;
		padding: 10px 12px;
		border-radius: 10px;
		background: var(--color-bg-tertiary);
	}

	.branch-row {
		display: flex;
		align-items: center;
		gap: 8px;
	}

	.branch-dot {
		width: 8px;
		height: 8px;
		border-radius: 50%;
		flex-shrink: 0;
	}

	.branch-dot-true { background: #10b981; }
	.branch-dot-false { background: #ef4444; }

	.branch-text {
		font-size: 12px;
		font-weight: 600;
		color: var(--color-text-primary);
	}

	.branch-hint {
		font-size: 10px;
		color: var(--color-text-muted);
		margin-left: auto;
	}
</style>
