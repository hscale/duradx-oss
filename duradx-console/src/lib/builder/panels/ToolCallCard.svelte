<script lang="ts">
	import type { ToolCallInfo } from '../ai/types';

	interface Props {
		toolCall: ToolCallInfo;
	}

	const { toolCall }: Props = $props();

	let expanded = $state(false);

	const TOOL_LABELS: Record<string, string> = {
		add_node: 'Add Step',
		connect_nodes: 'Connect',
		edit_node: 'Edit Step',
		delete_node: 'Delete Step',
		edit_workflow: 'Edit Workflow',
		validate_workflow: 'Validate',
		get_workflow_state: 'Read State'
	};

	const TOOL_ICONS: Record<string, string> = {
		add_node: 'M12 4v16m8-8H4',
		connect_nodes: 'M13.828 10.172a4 4 0 00-5.656 0l-4 4a4 4 0 105.656 5.656l1.102-1.101',
		edit_node: 'M11 5H6a2 2 0 00-2 2v11a2 2 0 002 2h11a2 2 0 002-2v-5m-1.414-9.414a2 2 0 112.828 2.828L11.828 15H9v-2.828l8.586-8.586z',
		delete_node: 'M19 7l-.867 12.142A2 2 0 0116.138 21H7.862a2 2 0 01-1.995-1.858L5 7m5 4v6m4-6v6m1-10V4a1 1 0 00-1-1h-4a1 1 0 00-1 1v3M4 7h16',
		edit_workflow: 'M10.325 4.317c.426-1.756 2.924-1.756 3.35 0a1.724 1.724 0 002.573 1.066c1.543-.94 3.31.826 2.37 2.37',
		validate_workflow: 'M9 12l2 2 4-4m6 2a9 9 0 11-18 0 9 9 0 0118 0z',
		get_workflow_state: 'M9 5H7a2 2 0 00-2 2v12a2 2 0 002 2h10a2 2 0 002-2V7a2 2 0 00-2-2h-2M9 5a2 2 0 002 2h2a2 2 0 002-2M9 5a2 2 0 012-2h2a2 2 0 012 2'
	};

	const statusColor = $derived(
		toolCall.status === 'done'
			? '#10b981'
			: toolCall.status === 'error'
				? '#ef4444'
				: toolCall.status === 'running'
					? '#f59e0b'
					: '#94a3b8'
	);

	const label = $derived(TOOL_LABELS[toolCall.name] ?? toolCall.name);
	const icon = $derived(TOOL_ICONS[toolCall.name] ?? 'M13 10V3L4 14h7v7l9-11h-7z');

	const summary = $derived(() => {
		const inp = toolCall.input;
		if (toolCall.name === 'add_node') return `${inp.type}: "${inp.label}"`;
		if (toolCall.name === 'connect_nodes') return `${inp.source_id} → ${inp.target_id}`;
		if (toolCall.name === 'edit_node') return `${inp.node_id}`;
		if (toolCall.name === 'delete_node') return `${inp.node_id}`;
		if (toolCall.name === 'edit_workflow') return Object.keys(inp).join(', ');
		return '';
	});
</script>

<div class="tool-card">
	<button class="tool-header" onclick={() => expanded = !expanded}>
		<div class="tool-status" style="background: {statusColor};"></div>
		<svg class="tool-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
			<path d={icon} />
		</svg>
		<span class="tool-label">{label}</span>
		{#if summary()}
			<span class="tool-summary">{summary()}</span>
		{/if}
		<svg class="chevron {expanded ? 'chevron-open' : ''}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
			<path d="M19 9l-7 7-7-7" />
		</svg>
	</button>

	{#if expanded}
		<div class="tool-details">
			{#if Object.keys(toolCall.input).length > 0}
				<div class="detail-section">
					<span class="detail-label">Input</span>
					<pre class="detail-code">{JSON.stringify(toolCall.input, null, 2)}</pre>
				</div>
			{/if}
			{#if toolCall.result}
				<div class="detail-section">
					<span class="detail-label">Result</span>
					<pre class="detail-code {toolCall.status === 'error' ? 'detail-error' : ''}">{toolCall.result}</pre>
				</div>
			{/if}
		</div>
	{/if}
</div>

<style>
	.tool-card {
		border-radius: 10px;
		border: 1px solid var(--color-border);
		background: var(--color-bg-tertiary);
		overflow: hidden;
		margin: 6px 0;
	}

	.tool-header {
		display: flex;
		align-items: center;
		gap: 6px;
		padding: 6px 10px;
		width: 100%;
		border: none;
		background: transparent;
		cursor: pointer;
		font-size: 12px;
		color: var(--color-text-secondary);
		text-align: left;
	}

	.tool-header:hover {
		background: rgba(0, 0, 0, 0.03);
	}

	:global(.dark) .tool-header:hover {
		background: rgba(255, 255, 255, 0.03);
	}

	.tool-status {
		width: 6px;
		height: 6px;
		border-radius: 50%;
		flex-shrink: 0;
	}

	.tool-icon {
		width: 14px;
		height: 14px;
		flex-shrink: 0;
		opacity: 0.6;
	}

	.tool-label {
		font-weight: 600;
		color: var(--color-text-primary);
		white-space: nowrap;
	}

	.tool-summary {
		flex: 1;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		opacity: 0.7;
		font-family: var(--duradx-font-code);
		font-size: 11px;
	}

	.chevron {
		width: 14px;
		height: 14px;
		flex-shrink: 0;
		opacity: 0.4;
		transition: transform 150ms;
	}

	.chevron-open {
		transform: rotate(180deg);
	}

	.tool-details {
		padding: 0 10px 8px;
		display: flex;
		flex-direction: column;
		gap: 6px;
	}

	.detail-section {
		display: flex;
		flex-direction: column;
		gap: 2px;
	}

	.detail-label {
		font-size: 10px;
		font-weight: 600;
		text-transform: uppercase;
		letter-spacing: 0.05em;
		color: var(--color-text-muted);
	}

	.detail-code {
		font-family: var(--duradx-font-code);
		font-size: 11px;
		line-height: 1.4;
		color: var(--color-text-secondary);
		background: var(--color-bg-primary);
		border-radius: 6px;
		padding: 6px 8px;
		margin: 0;
		overflow-x: auto;
		white-space: pre-wrap;
		word-break: break-all;
	}

	.detail-error {
		color: #ef4444;
	}
</style>
