<script lang="ts">
	import { Handle, Position } from '@xyflow/svelte';
	import type { FlowNodeData } from '../serialization/flow-adapter';

	interface Props {
		id: string;
		data: FlowNodeData;
	}

	const { id, data }: Props = $props();

	const borderColor = $derived(
		data.hasErrors ? '#ef4444' : data.isSelected ? '#7c3aed' : '#f97316'
	);

	const cfg = $derived(data.config as any);
	const condition = $derived(cfg?.condition || 'while ...');
	const maxIter = $derived(cfg?.maxIterations || 100);
</script>

<div class="loop-node group" style="--border-color: {borderColor};">
	<div class="loop-glass">
		<!-- Loop indicator ring -->
		<div class="loop-ring">
			<svg class="ring-svg" viewBox="0 0 32 32" fill="none">
				<circle cx="16" cy="16" r="13" stroke="#f97316" stroke-width="2" stroke-dasharray="6 3" opacity="0.3" />
				<path d="M16 6 L16 3 M16 3 L13 6 M16 3 L19 6" stroke="#f97316" stroke-width="1.5" stroke-linecap="round" />
			</svg>
		</div>

		<!-- Color accent -->
		<div class="loop-accent"></div>

		<div class="loop-content">
			<!-- Icon with circular arrow overlay -->
			<div class="loop-icon">
				<svg class="h-5 w-5" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
					<path d={data.icon} />
				</svg>
			</div>

			<div class="loop-text">
				<div class="loop-label">{data.label}</div>
				<div class="loop-condition">{condition}</div>
			</div>

			<!-- Iteration badge -->
			<div class="iter-badge" title="Max iterations">
				<svg class="h-3 w-3" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
					<path d="M4 4v5h.582m15.356 2A8.001 8.001 0 004.582 9m0 0H9m11 11v-5h-.581m0 0a8.003 8.003 0 01-15.357-2m15.357 2H15" />
				</svg>
				<span>{maxIter}</span>
			</div>

			{#if data.hasErrors}
				<div class="error-dot"></div>
			{/if}
		</div>
	</div>

	<!-- Output labels -->
	<div class="output-labels">
		<span class="output-label output-body">Loop Body</span>
		<span class="output-label output-exit">Exit</span>
	</div>

	<!-- Handles -->
	<Handle type="target" position={Position.Top} class="!bg-orange-400 !border-white dark:!border-gray-800 !w-3 !h-3 !-top-1.5" />
	<Handle type="source" position={Position.Bottom} id="body" style="left: 30%;" class="!bg-orange-400 !border-white dark:!border-gray-800 !w-3 !h-3 !-bottom-1.5" />
	<Handle type="source" position={Position.Bottom} id="exit" style="left: 70%;" class="!bg-emerald-500 !border-white dark:!border-gray-800 !w-3 !h-3 !-bottom-1.5" />
	<!-- Loop-back target on left side -->
	<Handle type="target" position={Position.Left} id="loop-back" class="!bg-orange-400 !border-white dark:!border-gray-800 !w-2.5 !h-2.5" />
</div>

<style>
	.loop-node {
		width: 240px;
		cursor: grab;
	}

	.loop-node:active {
		cursor: grabbing;
	}

	.loop-glass {
		position: relative;
		overflow: hidden;
		border-radius: 20px;
		border: 2px solid var(--border-color);
		border-style: dashed;
		background: rgba(255, 255, 255, 0.85);
		backdrop-filter: blur(12px);
		-webkit-backdrop-filter: blur(12px);
		box-shadow: 0 4px 16px rgba(249, 115, 22, 0.1), 0 1px 3px rgba(0, 0, 0, 0.04);
		transition: border-color 200ms, box-shadow 200ms;
	}

	:global(.dark) .loop-glass {
		background: rgba(30, 41, 59, 0.85);
	}

	.group:hover .loop-glass {
		box-shadow: 0 8px 24px rgba(249, 115, 22, 0.15), 0 2px 6px rgba(0, 0, 0, 0.06);
	}

	/* Loop ring indicator */
	.loop-ring {
		position: absolute;
		top: -8px;
		right: -8px;
		width: 32px;
		height: 32px;
		z-index: 1;
	}

	.ring-svg {
		width: 100%;
		height: 100%;
		animation: spin-slow 8s linear infinite;
	}

	@keyframes spin-slow {
		from { transform: rotate(0deg); }
		to { transform: rotate(360deg); }
	}

	.loop-accent {
		height: 3px;
		background: linear-gradient(90deg, #f97316, #f59e0b, #f97316);
	}

	.loop-content {
		display: flex;
		align-items: center;
		gap: 10px;
		padding: 12px 14px;
	}

	.loop-icon {
		flex-shrink: 0;
		width: 36px;
		height: 36px;
		border-radius: 50%;
		background: rgba(249, 115, 22, 0.1);
		color: #f97316;
		display: flex;
		align-items: center;
		justify-content: center;
	}

	.loop-text {
		flex: 1;
		min-width: 0;
	}

	.loop-label {
		font-size: 14px;
		font-weight: 600;
		color: #1e293b;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	:global(.dark) .loop-label {
		color: #f1f5f9;
	}

	.loop-condition {
		font-size: 10px;
		font-family: var(--duradx-font-code);
		color: #94a3b8;
		margin-top: 2px;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.iter-badge {
		flex-shrink: 0;
		display: flex;
		align-items: center;
		gap: 3px;
		padding: 2px 7px;
		border-radius: 8px;
		background: rgba(249, 115, 22, 0.08);
		color: #f97316;
		font-size: 10px;
		font-weight: 600;
	}

	.output-labels {
		display: flex;
		justify-content: space-between;
		width: 100%;
		margin-top: 6px;
		padding: 0 16px;
	}

	.output-label {
		font-size: 10px;
		font-weight: 600;
		padding: 1px 8px;
		border-radius: 6px;
	}

	.output-body {
		background: rgba(249, 115, 22, 0.1);
		color: #f97316;
	}

	.output-exit {
		background: rgba(16, 185, 129, 0.1);
		color: #10b981;
	}

	.error-dot {
		flex-shrink: 0;
		width: 8px;
		height: 8px;
		border-radius: 50%;
		background: #ef4444;
	}
</style>
