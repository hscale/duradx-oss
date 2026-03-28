<script lang="ts">
	import type { SignalConfig } from '../types';

	interface Props {
		config: SignalConfig;
		onchange: (config: SignalConfig) => void;
	}

	const { config, onchange }: Props = $props();

	function update(field: keyof SignalConfig, value: unknown) {
		onchange({ ...config, [field]: value });
	}
</script>

<div class="editor-fields">
	<div class="editor-field">
		<label class="editor-label">Signal Name</label>
		<input
			type="text"
			value={config.signalName}
			oninput={(e) => update('signalName', (e.target as HTMLInputElement).value)}
			class="editor-input"
			placeholder="e.g. approval_received"
		/>
	</div>
	<div class="editor-field">
		<label class="editor-label">Direction</label>
		<div class="toggle-group">
			<button
				type="button"
				class="toggle-btn {config.direction === 'receive' ? 'toggle-active' : ''}"
				onclick={() => update('direction', 'receive')}
			>Receive</button>
			<button
				type="button"
				class="toggle-btn {config.direction === 'send' ? 'toggle-active' : ''}"
				onclick={() => update('direction', 'send')}
			>Send</button>
		</div>
	</div>
	{#if config.direction === 'send'}
		<div class="editor-field">
			<label class="editor-label">Payload</label>
			<textarea
				value={config.payload ?? ''}
				oninput={(e) => update('payload', (e.target as HTMLTextAreaElement).value)}
				class="editor-textarea"
				rows="3"
				placeholder="Signal payload (JSON or expression)"
			></textarea>
		</div>
	{/if}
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
	.toggle-group { display: flex; gap: 4px; }
	.toggle-btn {
		flex: 1; padding: 6px 12px; border-radius: 8px;
		border: 1px solid var(--color-border); background: var(--color-bg-primary);
		color: var(--color-text-secondary); font-size: 12px; font-weight: 500;
		cursor: pointer; transition: all 150ms;
	}
	.toggle-active {
		background: var(--duradx-primary); color: white;
		border-color: var(--duradx-primary);
	}
</style>
