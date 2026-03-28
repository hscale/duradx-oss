<script lang="ts">
	import type { NotifyConfig } from '../types';

	interface Props {
		config: NotifyConfig;
		onchange: (config: NotifyConfig) => void;
	}

	const { config, onchange }: Props = $props();

	const channels = ['email', 'slack', 'webhook'] as const;

	function update(field: keyof NotifyConfig, value: unknown) {
		onchange({ ...config, [field]: value });
	}
</script>

<div class="editor-fields">
	<div class="editor-field">
		<label class="editor-label">Channel</label>
		<select
			value={config.channel}
			onchange={(e) => update('channel', (e.target as HTMLSelectElement).value)}
			class="editor-select"
		>
			{#each channels as ch}
				<option value={ch}>{ch.charAt(0).toUpperCase() + ch.slice(1)}</option>
			{/each}
		</select>
	</div>
	<div class="editor-field">
		<label class="editor-label">Target</label>
		<input
			type="text"
			value={config.target}
			oninput={(e) => update('target', (e.target as HTMLInputElement).value)}
			class="editor-input"
			placeholder={config.channel === 'email' ? 'user@example.com' : config.channel === 'slack' ? '#channel' : 'https://webhook.url'}
		/>
	</div>
	<div class="editor-field">
		<label class="editor-label">Message</label>
		<textarea
			value={config.message}
			oninput={(e) => update('message', (e.target as HTMLTextAreaElement).value)}
			class="editor-textarea"
			rows="3"
			placeholder="Notification message"
		></textarea>
	</div>
</div>

<style>
	.editor-fields { display: flex; flex-direction: column; gap: 10px; }
	.editor-field { display: flex; flex-direction: column; gap: 4px; }
	.editor-label { font-size: 12px; color: var(--color-text-secondary); }
	.editor-input, .editor-select, .editor-textarea {
		width: 100%; padding: 7px 10px; border-radius: 8px;
		border: 1px solid var(--color-border); background: var(--color-bg-primary);
		color: var(--color-text-primary); font-size: 13px; outline: none;
		font-family: inherit;
	}
	.editor-textarea { resize: vertical; }
	.editor-input:focus, .editor-select:focus, .editor-textarea:focus { border-color: var(--duradx-primary); }
</style>
