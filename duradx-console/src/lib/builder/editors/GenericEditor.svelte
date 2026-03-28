<script lang="ts">
	import type { StepConfig } from '../types';

	interface Props {
		config: StepConfig;
		onchange: (config: StepConfig) => void;
	}

	const { config, onchange }: Props = $props();

	let jsonText = $state(JSON.stringify(config, null, 2));
	let parseError = $state('');

	function handleChange(e: Event) {
		const value = (e.target as HTMLTextAreaElement).value;
		jsonText = value;
		try {
			const parsed = JSON.parse(value);
			onchange(parsed);
			parseError = '';
		} catch (err) {
			parseError = 'Invalid JSON';
		}
	}
</script>

<div class="editor-fields">
	<div class="editor-field">
		<label class="editor-label">Configuration (JSON)</label>
		<textarea
			value={jsonText}
			oninput={handleChange}
			class="editor-textarea"
			rows="8"
			spellcheck="false"
		></textarea>
		{#if parseError}
			<span class="editor-error">{parseError}</span>
		{/if}
	</div>
</div>

<style>
	.editor-fields { display: flex; flex-direction: column; gap: 10px; }
	.editor-field { display: flex; flex-direction: column; gap: 4px; }
	.editor-label { font-size: 12px; color: var(--color-text-secondary); }
	.editor-textarea {
		width: 100%; padding: 7px 10px; border-radius: 8px;
		border: 1px solid var(--color-border); background: var(--color-bg-primary);
		color: var(--color-text-primary); font-size: 12px; outline: none;
		font-family: var(--duradx-font-code); resize: vertical;
	}
	.editor-textarea:focus { border-color: var(--duradx-primary); }
	.editor-error { font-size: 11px; color: #ef4444; }
</style>
