<script lang="ts">
	import type { HttpCallConfig } from '../types';

	interface Props {
		config: HttpCallConfig;
		onchange: (config: HttpCallConfig) => void;
	}

	const { config, onchange }: Props = $props();

	const methods = ['GET', 'POST', 'PUT', 'PATCH', 'DELETE'] as const;

	function update(field: keyof HttpCallConfig, value: unknown) {
		onchange({ ...config, [field]: value });
	}
</script>

<div class="editor-fields">
	<div class="editor-row">
		<div class="editor-field" style="width: 100px;">
			<label class="editor-label">Method</label>
			<select
				value={config.method}
				onchange={(e) => update('method', (e.target as HTMLSelectElement).value)}
				class="editor-select"
			>
				{#each methods as m}
					<option value={m}>{m}</option>
				{/each}
			</select>
		</div>
		<div class="editor-field" style="flex: 1;">
			<label class="editor-label">URL</label>
			<input
				type="text"
				value={config.url}
				oninput={(e) => update('url', (e.target as HTMLInputElement).value)}
				class="editor-input"
				placeholder="https://api.example.com/endpoint"
			/>
		</div>
	</div>
	<div class="editor-field">
		<label class="editor-label">Headers (JSON)</label>
		<textarea
			value={config.headers ? JSON.stringify(config.headers, null, 2) : ''}
			oninput={(e) => {
				try {
					update('headers', JSON.parse((e.target as HTMLTextAreaElement).value));
				} catch { /* ignore parse errors while typing */ }
			}}
			class="editor-textarea"
			rows="3"
			placeholder={"Content-Type: application/json"}
		></textarea>
	</div>
	{#if config.method !== 'GET'}
		<div class="editor-field">
			<label class="editor-label">Body</label>
			<textarea
				value={config.body ?? ''}
				oninput={(e) => update('body', (e.target as HTMLTextAreaElement).value)}
				class="editor-textarea"
				rows="3"
				placeholder="Request body"
			></textarea>
		</div>
	{/if}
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
	.editor-row { display: flex; gap: 8px; }
	.editor-field { display: flex; flex-direction: column; gap: 4px; }
	.editor-label { font-size: 12px; color: var(--color-text-secondary); }
	.editor-input, .editor-select, .editor-textarea {
		width: 100%;
		padding: 7px 10px;
		border-radius: 8px;
		border: 1px solid var(--color-border);
		background: var(--color-bg-primary);
		color: var(--color-text-primary);
		font-size: 13px;
		outline: none;
		font-family: inherit;
	}
	.editor-textarea { resize: vertical; font-family: var(--duradx-font-code); font-size: 12px; }
	.editor-input:focus, .editor-select:focus, .editor-textarea:focus { border-color: var(--duradx-primary); }
</style>
