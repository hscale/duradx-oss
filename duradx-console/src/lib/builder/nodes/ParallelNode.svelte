<script lang="ts">
	import { Handle, Position } from '@xyflow/svelte';
	import type { FlowNodeData } from '../serialization/flow-adapter';

	interface Props {
		id: string;
		data: FlowNodeData;
	}

	const { id, data }: Props = $props();

	const borderColor = $derived(
		data.hasErrors ? '#ef4444' : data.isSelected ? '#7c3aed' : '#a855f7'
	);

	const cfg = $derived(data.config as any);
	const branchCount = $derived(cfg?.branches?.length || 0);
	const waitAll = $derived(cfg?.waitAll !== false);
</script>

<div class="parallel-node group" style="--border-color: {borderColor};">
	<!-- Fork bar -->
	<div class="fork-bar">
		<div class="fork-line"></div>
		<div class="fork-dots">
			<span class="fork-dot"></span>
			<span class="fork-dot"></span>
			<span class="fork-dot"></span>
		</div>
	</div>

	<!-- Main card -->
	<div class="parallel-glass">
		<div class="parallel-accent"></div>
		<div class="parallel-content">
			<div class="parallel-icon">
				<svg class="h-5 w-5" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
					<path d={data.icon} />
				</svg>
			</div>
			<div class="parallel-text">
				<div class="parallel-label">{data.label}</div>
				<div class="parallel-meta">
					{#if branchCount > 0}
						<span class="meta-badge">{branchCount} branches</span>
					{/if}
					<span class="meta-badge meta-mode">{waitAll ? 'Wait All' : 'First Wins'}</span>
				</div>
			</div>
			{#if data.hasErrors}
				<div class="error-dot"></div>
			{/if}
		</div>
	</div>

	<!-- Join bar -->
	<div class="join-bar">
		<div class="join-dots">
			<span class="join-dot"></span>
			<span class="join-dot"></span>
			<span class="join-dot"></span>
		</div>
		<div class="join-line"></div>
	</div>

	<!-- Handles -->
	<Handle type="target" position={Position.Top} class="!bg-purple-400 !border-white dark:!border-gray-800 !w-3 !h-3 !-top-1.5" />
	<Handle type="source" position={Position.Bottom} id="branch-0" style="left: 20%;" class="!bg-purple-400 !border-white dark:!border-gray-800 !w-2.5 !h-2.5 !-bottom-1.5" />
	<Handle type="source" position={Position.Bottom} id="branch-1" style="left: 50%;" class="!bg-purple-400 !border-white dark:!border-gray-800 !w-2.5 !h-2.5 !-bottom-1.5" />
	<Handle type="source" position={Position.Bottom} id="branch-2" style="left: 80%;" class="!bg-purple-400 !border-white dark:!border-gray-800 !w-2.5 !h-2.5 !-bottom-1.5" />
</div>

<style>
	.parallel-node {
		width: 260px;
		cursor: grab;
		display: flex;
		flex-direction: column;
		align-items: center;
	}

	.parallel-node:active {
		cursor: grabbing;
	}

	/* Fork/Join bars */
	.fork-bar, .join-bar {
		display: flex;
		flex-direction: column;
		align-items: center;
		gap: 2px;
		width: 100%;
	}

	.fork-line, .join-line {
		width: 80%;
		height: 2px;
		background: linear-gradient(90deg, transparent, #a855f7, transparent);
		border-radius: 1px;
	}

	.fork-dots, .join-dots {
		display: flex;
		justify-content: space-around;
		width: 80%;
	}

	.fork-dot, .join-dot {
		width: 5px;
		height: 5px;
		border-radius: 50%;
		background: #a855f7;
		opacity: 0.5;
	}

	/* Main card */
	.parallel-glass {
		position: relative;
		overflow: hidden;
		border-radius: 16px;
		border: 2px solid var(--border-color);
		background: rgba(255, 255, 255, 0.85);
		backdrop-filter: blur(12px);
		-webkit-backdrop-filter: blur(12px);
		box-shadow: 0 4px 16px rgba(168, 85, 247, 0.1), 0 1px 3px rgba(0, 0, 0, 0.04);
		margin: 4px 0;
		width: 100%;
		transition: border-color 200ms, box-shadow 200ms;
	}

	:global(.dark) .parallel-glass {
		background: rgba(30, 41, 59, 0.85);
	}

	.group:hover .parallel-glass {
		box-shadow: 0 8px 24px rgba(168, 85, 247, 0.15), 0 2px 6px rgba(0, 0, 0, 0.06);
	}

	.parallel-accent {
		height: 3px;
		background: linear-gradient(90deg, #a855f7, #6366f1, #a855f7);
	}

	.parallel-content {
		display: flex;
		align-items: center;
		gap: 12px;
		padding: 12px 16px;
	}

	.parallel-icon {
		flex-shrink: 0;
		width: 36px;
		height: 36px;
		border-radius: 10px;
		background: rgba(168, 85, 247, 0.1);
		color: #a855f7;
		display: flex;
		align-items: center;
		justify-content: center;
	}

	.parallel-text {
		flex: 1;
		min-width: 0;
	}

	.parallel-label {
		font-size: 14px;
		font-weight: 600;
		color: #1e293b;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	:global(.dark) .parallel-label {
		color: #f1f5f9;
	}

	.parallel-meta {
		display: flex;
		gap: 4px;
		margin-top: 4px;
	}

	.meta-badge {
		font-size: 10px;
		font-weight: 500;
		padding: 1px 6px;
		border-radius: 5px;
		background: rgba(168, 85, 247, 0.08);
		color: #a855f7;
	}

	.meta-mode {
		background: rgba(99, 102, 241, 0.08);
		color: #6366f1;
	}

	.error-dot {
		flex-shrink: 0;
		width: 8px;
		height: 8px;
		border-radius: 50%;
		background: #ef4444;
	}
</style>
