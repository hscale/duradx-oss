<script lang="ts">
	import type { WaitConfig } from '../types';

	interface Props {
		config: WaitConfig;
		onchange: (config: WaitConfig) => void;
	}

	const { config, onchange }: Props = $props();
</script>

<div class="editor-fields">
	<div class="editor-field">
		<label class="editor-label">Duration (ISO 8601)</label>
		<input
			type="text"
			value={config.duration}
			oninput={(e) => onchange({ ...config, duration: (e.target as HTMLInputElement).value })}
			class="editor-input"
			placeholder="PT5S, PT1M, PT1H"
		/>
		<span class="editor-hint">e.g. PT5S = 5 seconds, PT1M = 1 minute, PT1H30M = 1.5 hours</span>
	</div>
</div>

<style>
	.editor-fields { display: flex; flex-direction: column; gap: 10px; }
	.editor-field { display: flex; flex-direction: column; gap: 4px; }
	.editor-label { font-size: 12px; color: var(--color-text-secondary); }
	.editor-input {
		width: 100%; padding: 7px 10px; border-radius: 8px;
		border: 1px solid var(--color-border); background: var(--color-bg-primary);
		color: var(--color-text-primary); font-size: 13px; outline: none;
	}
	.editor-input:focus { border-color: var(--duradx-primary); }
	.editor-hint { font-size: 11px; color: var(--color-text-muted); }
</style>
