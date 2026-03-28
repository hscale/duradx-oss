<script lang="ts">
	import { Handle, Position } from '@xyflow/svelte';
	import type { FlowNodeData } from '../serialization/flow-adapter';

	interface Props {
		id: string;
		data: FlowNodeData;
	}

	const { id, data }: Props = $props();

	const borderColor = $derived(
		data.hasErrors ? '#ef4444' : data.isSelected ? '#7c3aed' : '#f59e0b'
	);

	const expression = $derived((data.config as any)?.expression || 'if ...?');
</script>

<div class="condition-node group" style="--border-color: {borderColor};">
	<!-- Diamond shape via rotated square -->
	<div class="diamond-wrapper">
		<div class="diamond">
			<div class="diamond-inner">
				<!-- Icon -->
				<div class="diamond-icon">
					<svg class="h-5 w-5" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
						<path d={data.icon} />
					</svg>
				</div>
			</div>
		</div>
	</div>

	<!-- Label card below diamond -->
	<div class="label-card">
		<div class="label-text">{data.label}</div>
		<div class="expression-text">{expression}</div>
	</div>

	<!-- Output labels -->
	<div class="branch-labels">
		<span class="branch-label branch-true">True</span>
		<span class="branch-label branch-false">False</span>
	</div>

	{#if data.hasErrors}
		<div class="error-dot"></div>
	{/if}

	<!-- Handles -->
	<Handle type="target" position={Position.Top} class="!bg-amber-400 !border-white dark:!border-gray-800 !w-3 !h-3 !-top-1.5" />
	<Handle type="source" position={Position.Bottom} id="true" style="left: 30%;" class="!bg-emerald-500 !border-white dark:!border-gray-800 !w-3 !h-3 !-bottom-1.5" />
	<Handle type="source" position={Position.Bottom} id="false" style="left: 70%;" class="!bg-red-400 !border-white dark:!border-gray-800 !w-3 !h-3 !-bottom-1.5" />
</div>

<style>
	.condition-node {
		width: 200px;
		display: flex;
		flex-direction: column;
		align-items: center;
		cursor: grab;
	}

	.condition-node:active {
		cursor: grabbing;
	}

	.diamond-wrapper {
		width: 72px;
		height: 72px;
		display: flex;
		align-items: center;
		justify-content: center;
	}

	.diamond {
		width: 56px;
		height: 56px;
		transform: rotate(45deg);
		border-radius: 12px;
		border: 2px solid var(--border-color);
		background: rgba(255, 255, 255, 0.9);
		backdrop-filter: blur(12px);
		-webkit-backdrop-filter: blur(12px);
		box-shadow: 0 4px 16px rgba(245, 158, 11, 0.12), 0 1px 3px rgba(0, 0, 0, 0.04);
		transition: border-color 200ms, box-shadow 200ms, transform 200ms;
		overflow: hidden;
	}

	:global(.dark) .diamond {
		background: rgba(30, 41, 59, 0.9);
	}

	.group:hover .diamond {
		box-shadow: 0 8px 24px rgba(245, 158, 11, 0.18), 0 2px 6px rgba(0, 0, 0, 0.06);
	}

	.diamond-inner {
		width: 100%;
		height: 100%;
		transform: rotate(-45deg);
		display: flex;
		align-items: center;
		justify-content: center;
	}

	.diamond-icon {
		color: #f59e0b;
	}

	.label-card {
		margin-top: 4px;
		padding: 6px 12px;
		border-radius: 10px;
		background: rgba(255, 255, 255, 0.85);
		backdrop-filter: blur(8px);
		-webkit-backdrop-filter: blur(8px);
		border: 1px solid rgba(245, 158, 11, 0.2);
		text-align: center;
		max-width: 100%;
	}

	:global(.dark) .label-card {
		background: rgba(30, 41, 59, 0.85);
	}

	.label-text {
		font-size: 13px;
		font-weight: 600;
		color: #1e293b;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	:global(.dark) .label-text {
		color: #f1f5f9;
	}

	.expression-text {
		font-size: 10px;
		font-family: var(--duradx-font-code);
		color: #94a3b8;
		margin-top: 2px;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		max-width: 170px;
	}

	.branch-labels {
		display: flex;
		justify-content: space-between;
		width: 100%;
		margin-top: 6px;
		padding: 0 10px;
	}

	.branch-label {
		font-size: 10px;
		font-weight: 600;
		padding: 1px 8px;
		border-radius: 6px;
		letter-spacing: 0.02em;
	}

	.branch-true {
		background: rgba(16, 185, 129, 0.1);
		color: #10b981;
	}

	.branch-false {
		background: rgba(239, 68, 68, 0.1);
		color: #ef4444;
	}

	.error-dot {
		position: absolute;
		top: 0;
		right: 20%;
		width: 8px;
		height: 8px;
		border-radius: 50%;
		background: #ef4444;
		animation: pulse-error 2s infinite;
	}

	@keyframes pulse-error {
		0%, 100% { opacity: 1; }
		50% { opacity: 0.5; }
	}
</style>
