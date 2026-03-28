<script lang="ts">
	import type { ChildWorkflowConfig } from '../types';

	interface Props {
		config: ChildWorkflowConfig;
		onchange: (config: ChildWorkflowConfig) => void;
	}

	const { config, onchange }: Props = $props();

	function update(field: keyof ChildWorkflowConfig, value: unknown) {
		onchange({ ...config, [field]: value });
	}
</script>

<div class="editor-fields">
	<div class="editor-field">
		<label class="editor-label">Workflow Name</label>
		<input
			type="text"
			value={config.workflowName}
			oninput={(e) => update('workflowName', (e.target as HTMLInputElement).value)}
			class="editor-input"
			placeholder="e.g. billing/process-payment"
		/>
	</div>
	<div class="editor-field">
		<label class="editor-label">Input</label>
		<textarea
			value={config.input ?? ''}
			oninput={(e) => update('input', (e.target as HTMLTextAreaElement).value)}
			class="editor-textarea"
			rows="3"
			placeholder="JSON input for child workflow"
		></textarea>
	</div>
	<div class="editor-field">
		<label class="editor-label">Task Queue</label>
		<input
			type="text"
			value={config.taskQueue ?? ''}
			oninput={(e) => update('taskQueue', (e.target as HTMLInputElement).value)}
			class="editor-input"
			placeholder="default (inherits if empty)"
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
</style>
