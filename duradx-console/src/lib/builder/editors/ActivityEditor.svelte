<script lang="ts">
	import type { ActivityConfig } from '../types';

	interface Props {
		config: ActivityConfig;
		onchange: (config: ActivityConfig) => void;
	}

	const { config, onchange }: Props = $props();

	function update(field: keyof ActivityConfig, value: unknown) {
		onchange({ ...config, [field]: value });
	}
</script>

<div class="editor-fields">
	<div class="editor-field">
		<label class="editor-label">Function Name</label>
		<input
			type="text"
			value={config.functionName}
			oninput={(e) => update('functionName', (e.target as HTMLInputElement).value)}
			class="editor-input"
			placeholder="e.g. processOrder"
		/>
	</div>
	<div class="editor-field">
		<label class="editor-label">Task Queue</label>
		<input
			type="text"
			value={config.taskQueue}
			oninput={(e) => update('taskQueue', (e.target as HTMLInputElement).value)}
			class="editor-input"
			placeholder="default"
		/>
	</div>
	<div class="editor-field">
		<label class="editor-label">Timeout (seconds)</label>
		<input
			type="number"
			value={config.timeout ?? ''}
			oninput={(e) => update('timeout', parseInt((e.target as HTMLInputElement).value) || undefined)}
			class="editor-input"
			placeholder="30"
			min="0"
		/>
	</div>
</div>

<style>
	.editor-fields { display: flex; flex-direction: column; gap: 10px; }
	.editor-field { display: flex; flex-direction: column; gap: 4px; }
	.editor-label { font-size: 12px; color: var(--color-text-secondary); }
	.editor-input {
		width: 100%;
		padding: 7px 10px;
		border-radius: 8px;
		border: 1px solid var(--color-border);
		background: var(--color-bg-primary);
		color: var(--color-text-primary);
		font-size: 13px;
		outline: none;
	}
	.editor-input:focus { border-color: var(--duradx-primary); }
</style>
