<script lang="ts">
	import { Handle, Position } from '@xyflow/svelte';
	import type { FlowNodeData } from '../serialization/flow-adapter';
	import { STEP_TYPE_REGISTRY } from '../constants';

	interface Props {
		id: string;
		data: FlowNodeData;
	}

	const { id, data }: Props = $props();

	const info = $derived(STEP_TYPE_REGISTRY[data.stepType]);

	const borderColor = $derived(
		data.hasErrors ? '#ef4444' : data.isSelected ? '#7c3aed' : data.colorHex
	);

	const bgOpacity = $derived(data.isSelected ? '0.12' : '0.06');
</script>

<div
	class="builder-node group relative"
	style="
		--node-color: {data.colorHex};
		--border-color: {borderColor};
		--bg-opacity: {bgOpacity};
	"
>
	<!-- Glass panel -->
	<div class="node-glass">
		<!-- Color accent bar -->
		<div class="node-accent" style="background: {data.colorHex};"></div>

		<div class="node-content">
			<!-- Icon -->
			<div class="node-icon" style="background: {data.colorHex}20; color: {data.colorHex};">
				<svg class="h-5 w-5" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
					<path d={data.icon} />
				</svg>
			</div>

			<!-- Label & type -->
			<div class="node-text">
				<div class="node-label">{data.label}</div>
				<div class="node-type">{info?.label ?? data.stepType}</div>
			</div>

			<!-- Error indicator -->
			{#if data.hasErrors}
				<div class="node-error-dot"></div>
			{/if}
		</div>
	</div>

	<!-- Handles -->
	<Handle type="target" position={Position.Top} class="!bg-gray-400 !border-white dark:!border-gray-800 !w-3 !h-3 !-top-1.5" />
	<Handle type="source" position={Position.Bottom} class="!bg-gray-400 !border-white dark:!border-gray-800 !w-3 !h-3 !-bottom-1.5" />
</div>

<style>
	.builder-node {
		width: 240px;
		cursor: grab;
	}

	.builder-node:active {
		cursor: grabbing;
	}

	.node-glass {
		position: relative;
		overflow: hidden;
		border-radius: 16px;
		border: 2px solid var(--border-color);
		background: rgba(255, 255, 255, 0.85);
		backdrop-filter: blur(12px);
		-webkit-backdrop-filter: blur(12px);
		box-shadow:
			0 4px 16px rgba(0, 0, 0, 0.06),
			0 1px 3px rgba(0, 0, 0, 0.04);
		transition:
			border-color 200ms ease,
			box-shadow 200ms ease,
			transform 200ms ease;
	}

	:global(.dark) .node-glass {
		background: rgba(30, 41, 59, 0.85);
	}

	.group:hover .node-glass {
		box-shadow:
			0 8px 24px rgba(0, 0, 0, 0.1),
			0 2px 6px rgba(0, 0, 0, 0.06);
		transform: translateY(-1px);
	}

	.node-accent {
		height: 3px;
		width: 100%;
	}

	.node-content {
		display: flex;
		align-items: center;
		gap: 12px;
		padding: 14px 16px;
	}

	.node-icon {
		flex-shrink: 0;
		width: 36px;
		height: 36px;
		border-radius: 10px;
		display: flex;
		align-items: center;
		justify-content: center;
	}

	.node-text {
		flex: 1;
		min-width: 0;
	}

	.node-label {
		font-size: 14px;
		font-weight: 600;
		color: #1e293b;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	:global(.dark) .node-label {
		color: #f1f5f9;
	}

	.node-type {
		font-size: 11px;
		color: #94a3b8;
		margin-top: 1px;
	}

	.node-error-dot {
		flex-shrink: 0;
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
