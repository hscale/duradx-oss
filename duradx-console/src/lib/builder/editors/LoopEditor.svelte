<script lang="ts">
	import type { LoopConfig } from '../types';

	interface Props {
		config: LoopConfig;
		onchange: (config: LoopConfig) => void;
	}

	const { config, onchange }: Props = $props();

	function update(field: keyof LoopConfig, value: unknown) {
		onchange({ ...config, [field]: value });
	}
</script>

<div class="editor-fields">
	<div class="editor-field">
		<label class="editor-label">Condition</label>
		<textarea
			value={config.condition}
			oninput={(e) => update('condition', (e.target as HTMLTextAreaElement).value)}
			class="editor-textarea"
			rows="2"
			placeholder="e.g. items.length > 0"
		></textarea>
		<span class="editor-hint">Loop continues while this expression is true</span>
	</div>

	<div class="editor-field">
		<label class="editor-label">Max Iterations</label>
		<input
			type="number"
			value={config.maxIterations}
			oninput={(e) => update('maxIterations', parseInt((e.target as HTMLInputElement).value) || 100)}
			class="editor-input"
			min="1"
			max="10000"
		/>
		<span class="editor-hint">Safety limit to prevent infinite loops</span>
	</div>

	<div class="branch-info">
		<div class="branch-row">
			<span class="branch-dot branch-dot-body"></span>
			<span class="branch-text">Loop Body</span>
			<span class="branch-hint">Orange handle (left) → loop steps</span>
		</div>
		<div class="branch-row">
			<span class="branch-dot branch-dot-exit"></span>
			<span class="branch-text">Exit</span>
			<span class="branch-hint">Green handle (right) → next step</span>
		</div>
		<div class="branch-row">
			<span class="branch-dot branch-dot-back"></span>
			<span class="branch-text">Loop Back</span>
			<span class="branch-hint">Left handle ← connect from last body step</span>
		</div>
	</div>
</div>

<style>
	.editor-fields { display: flex; flex-direction: column; gap: 10px; }
	.editor-field { display: flex; flex-direction: column; gap: 4px; }
	.editor-label { font-size: 12px; color: var(--color-text-secondary); }
	.editor-textarea, .editor-input {
		width: 100%; padding: 7px 10px; border-radius: 8px;
		border: 1px solid var(--color-border); background: var(--color-bg-primary);
		color: var(--color-text-primary); font-size: 13px; outline: none;
	}
	.editor-textarea { font-family: var(--duradx-font-code); font-size: 12px; resize: vertical; }
	.editor-textarea:focus, .editor-input:focus { border-color: var(--duradx-primary); }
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

	.branch-dot-body { background: #f97316; }
	.branch-dot-exit { background: #10b981; }
	.branch-dot-back { background: #f97316; border: 1px dashed #f97316; background: transparent; }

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
