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

	const displayLabel = $derived(label || data?.condition || '');
</script>

<BaseEdge
	{id}
	path={path[0]}
	style="stroke: {selected ? '#7c3aed' : '#f59e0b'}; stroke-width: {selected ? 2.5 : 1.5}; stroke-dasharray: 6 3;"
/>

{#if displayLabel}
	<foreignObject
		x={(sourceX + targetX) / 2 - 50}
		y={(sourceY + targetY) / 2 - 12}
		width="100"
		height="24"
		class="pointer-events-none"
	>
		<div class="cond-label">
			{displayLabel}
		</div>
	</foreignObject>
{/if}

<style>
	.cond-label {
		font-size: 10px;
		font-weight: 600;
		color: #92400e;
		background: rgba(254, 243, 199, 0.9);
		backdrop-filter: blur(4px);
		border: 1px solid rgba(245, 158, 11, 0.3);
		border-radius: 6px;
		padding: 2px 8px;
		text-align: center;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}

	:global(.dark) .cond-label {
		background: rgba(120, 53, 15, 0.5);
		color: #fde68a;
		border-color: rgba(245, 158, 11, 0.3);
	}
</style>
