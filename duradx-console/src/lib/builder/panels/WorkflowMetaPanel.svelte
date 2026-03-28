<script lang="ts">
	import { builderStore } from '../store/builder-store.svelte';
	import { validationStore } from '../store/validation-store.svelte';

	const wf = $derived(builderStore.workflow);

	function update(field: string, value: unknown) {
		builderStore.updateWorkflowMeta({ [field]: value });
	}
</script>

<div class="meta-panel">
	<div class="meta-header">
		<svg class="h-5 w-5 text-violet-500" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
			<path d="M9 5H7a2 2 0 00-2 2v12a2 2 0 002 2h10a2 2 0 002-2V7a2 2 0 00-2-2h-2M9 5a2 2 0 002 2h2a2 2 0 002-2M9 5a2 2 0 012-2h2a2 2 0 012 2" />
		</svg>
		<span class="meta-title">Workflow Settings</span>
	</div>

	<div class="meta-fields">
		<div class="field">
			<label class="field-label">Name</label>
			<input
				type="text"
				value={wf.name}
				oninput={(e) => update('name', (e.target as HTMLInputElement).value)}
				class="field-input"
				placeholder="Workflow name"
			/>
		</div>

		<div class="field">
			<label class="field-label">Description</label>
			<textarea
				value={wf.description}
				oninput={(e) => update('description', (e.target as HTMLTextAreaElement).value)}
				class="field-textarea"
				placeholder="Describe this workflow"
				rows="3"
			></textarea>
		</div>

		<div class="field-row">
			<div class="field">
				<label class="field-label">Queue</label>
				<input
					type="text"
					value={wf.queueName}
					oninput={(e) => update('queueName', (e.target as HTMLInputElement).value)}
					class="field-input"
					placeholder="default"
				/>
			</div>
			<div class="field">
				<label class="field-label">Priority</label>
				<input
					type="number"
					value={wf.priority}
					oninput={(e) => update('priority', parseInt((e.target as HTMLInputElement).value) || 0)}
					class="field-input"
					min="0"
					max="100"
				/>
			</div>
		</div>

		<div class="field-row">
			<div class="field">
				<label class="field-label">Timeout (seconds)</label>
				<input
					type="number"
					value={wf.timeout}
					oninput={(e) => update('timeout', parseInt((e.target as HTMLInputElement).value) || 3600)}
					class="field-input"
					min="0"
				/>
			</div>
			<div class="field">
				<label class="field-label">Version</label>
				<input
					type="number"
					value={wf.version}
					class="field-input"
					disabled
				/>
			</div>
		</div>

		<div class="field">
			<label class="field-label">Retry Policy</label>
			<div class="retry-grid">
				<div class="retry-field">
					<span class="retry-label">Max Attempts</span>
					<input
						type="number"
						value={wf.retryPolicy.maxAttempts}
						oninput={(e) => update('retryPolicy', { ...wf.retryPolicy, maxAttempts: parseInt((e.target as HTMLInputElement).value) || 3 })}
						class="field-input"
						min="1"
					/>
				</div>
				<div class="retry-field">
					<span class="retry-label">Initial Interval</span>
					<input
						type="text"
						value={wf.retryPolicy.initialInterval}
						oninput={(e) => update('retryPolicy', { ...wf.retryPolicy, initialInterval: (e.target as HTMLInputElement).value })}
						class="field-input"
						placeholder="1s"
					/>
				</div>
				<div class="retry-field">
					<span class="retry-label">Backoff</span>
					<input
						type="number"
						value={wf.retryPolicy.backoffCoefficient}
						oninput={(e) => update('retryPolicy', { ...wf.retryPolicy, backoffCoefficient: parseFloat((e.target as HTMLInputElement).value) || 2 })}
						class="field-input"
						min="1"
						step="0.5"
					/>
				</div>
			</div>
		</div>
	</div>

	<!-- Stats -->
	<div class="meta-stats">
		<div class="stat">
			<span class="stat-value">{builderStore.nodes.length}</span>
			<span class="stat-label">Steps</span>
		</div>
		<div class="stat">
			<span class="stat-value">{builderStore.edges.length}</span>
			<span class="stat-label">Connections</span>
		</div>
		<div class="stat">
			<span class="stat-value {validationStore.isValid ? 'text-green-500' : 'text-red-500'}">{validationStore.errors.length}</span>
			<span class="stat-label">Errors</span>
		</div>
	</div>
</div>

<style>
	.meta-panel {
		display: flex;
		flex-direction: column;
		height: 100%;
		overflow-y: auto;
	}

	.meta-header {
		display: flex;
		align-items: center;
		gap: 8px;
		padding: 14px 16px;
		border-bottom: 1px solid var(--color-border);
	}

	.meta-title {
		font-size: 14px;
		font-weight: 600;
		color: var(--color-text-primary);
	}

	.meta-fields {
		padding: 12px 16px;
		display: flex;
		flex-direction: column;
		gap: 14px;
	}

	.field {
		flex: 1;
	}

	.field-label {
		display: block;
		font-size: 11px;
		font-weight: 600;
		text-transform: uppercase;
		letter-spacing: 0.05em;
		color: var(--color-text-muted);
		margin-bottom: 6px;
	}

	.field-input {
		width: 100%;
		padding: 8px 12px;
		border-radius: 10px;
		border: 1px solid var(--color-border);
		background: var(--color-bg-primary);
		color: var(--color-text-primary);
		font-size: 13px;
		outline: none;
		transition: border-color 200ms;
	}

	.field-input:focus {
		border-color: var(--duradx-primary);
	}

	.field-input:disabled {
		opacity: 0.5;
		cursor: not-allowed;
	}

	.field-textarea {
		width: 100%;
		padding: 8px 12px;
		border-radius: 10px;
		border: 1px solid var(--color-border);
		background: var(--color-bg-primary);
		color: var(--color-text-primary);
		font-size: 13px;
		outline: none;
		resize: vertical;
		transition: border-color 200ms;
	}

	.field-textarea:focus {
		border-color: var(--duradx-primary);
	}

	.field-row {
		display: flex;
		gap: 12px;
	}

	.retry-grid {
		display: grid;
		grid-template-columns: 1fr 1fr 1fr;
		gap: 8px;
	}

	.retry-field {
		display: flex;
		flex-direction: column;
		gap: 4px;
	}

	.retry-label {
		font-size: 10px;
		color: var(--color-text-muted);
	}

	.meta-stats {
		margin-top: auto;
		display: flex;
		border-top: 1px solid var(--color-border);
		padding: 12px 16px;
		gap: 16px;
	}

	.stat {
		display: flex;
		flex-direction: column;
		align-items: center;
		flex: 1;
	}

	.stat-value {
		font-size: 18px;
		font-weight: 700;
		color: var(--color-text-primary);
	}

	.stat-label {
		font-size: 10px;
		color: var(--color-text-muted);
		text-transform: uppercase;
		letter-spacing: 0.05em;
	}
</style>
