<script lang="ts">
	import type { TransformConfig } from '../types';

	interface Props {
		config: TransformConfig;
		onchange: (config: TransformConfig) => void;
	}

	const { config, onchange }: Props = $props();

	function update(field: keyof TransformConfig, value: unknown) {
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
			rows="4"
			placeholder="e.g. input.items.map(i => i.total)"
		></textarea>
		<span class="editor-hint">JavaScript expression to transform the data</span>
	</div>
	<div class="editor-field">
		<label class="editor-label">Output Variable</label>
		<input
			type="text"
			value={config.outputVariable ?? ''}
			oninput={(e) => update('outputVariable', (e.target as HTMLInputElement).value)}
			class="editor-input"
			placeholder="e.g. transformedData"
		/>
	</div>
</div>

<style>
	.editor-fields { display: flex; flex-direction: column; gap: 10px; }
	.editor-field { display: flex; flex-direction: column; gap: 4px; }
	.editor-label { font-size: 12px; color: var(--color-text-secondary); }
	.editor-input, .editor-textarea {
		width: 100%; padding: 7px 10px; border-radius: 8px;
		border: 1px solid var(--color-border); background: var(--color-bg-primary);
		color: var(--color-text-primary); font-size: 13px; outline: none;
	}
	.editor-textarea { resize: vertical; font-family: var(--duradx-font-code); font-size: 12px; }
	.editor-input:focus, .editor-textarea:focus { border-color: var(--duradx-primary); }
	.editor-hint { font-size: 11px; color: var(--color-text-muted); }
</style>
