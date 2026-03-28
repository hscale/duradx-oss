<script lang="ts">
	import { BaseEdge, getBezierPath } from '@xyflow/svelte';

	interface Props {
		id: string;
		sourceX: number;
		sourceY: number;
		targetX: number;
		targetY: number;
		sourcePosition: string;
		targetPosition: string;
		data?: { edgeType?: string; condition?: string };
		label?: string;
		selected?: boolean;
	}

	const { id, sourceX, sourceY, targetX, targetY, sourcePosition, targetPosition, data, label, selected }: Props = $props();

	const path = $derived(getBezierPath({
		sourceX, sourceY, targetX, targetY,
		sourcePosition: sourcePosition as any,
		targetPosition: targetPosition as any
	}));
</script>

<BaseEdge
	{id}
	path={path[0]}
	style="stroke: {selected ? '#7c3aed' : '#94a3b8'}; stroke-width: {selected ? 2.5 : 1.5};"
/>

{#if label}
	<foreignObject
		x={(sourceX + targetX) / 2 - 40}
		y={(sourceY + targetY) / 2 - 12}
		width="80"
		height="24"
		class="pointer-events-none"
	>
		<div class="edge-label">
			{label}
		</div>
	</foreignObject>
{/if}

<style>
	.edge-label {
		font-size: 10px;
		font-weight: 500;
		color: #64748b;
		background: rgba(255, 255, 255, 0.9);
		backdrop-filter: blur(4px);
		border-radius: 6px;
		padding: 2px 8px;
		text-align: center;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}

	:global(.dark) .edge-label {
		background: rgba(30, 41, 59, 0.9);
		color: #94a3b8;
	}
</style>
