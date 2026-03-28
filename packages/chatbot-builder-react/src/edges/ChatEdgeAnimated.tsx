import React from 'react';
import { BaseEdge, getBezierPath, type EdgeProps } from '@xyflow/react';

const ChatEdgeAnimated: React.FC<EdgeProps> = ({
	id,
	sourceX,
	sourceY,
	targetX,
	targetY,
	sourcePosition,
	targetPosition,
	selected,
	label,
	markerEnd,
}) => {
	const [edgePath, labelX, labelY] = getBezierPath({
		sourceX,
		sourceY,
		targetX,
		targetY,
		sourcePosition,
		targetPosition,
	});

	return (
		<>
			<BaseEdge
				id={id}
				path={edgePath}
				markerEnd={markerEnd}
				style={{
					stroke: selected ? '#7c3aed' : '#14b8a6',
					strokeWidth: selected ? 2.5 : 1.5,
					strokeDasharray: '6 3',
					animation: 'chatEdgeDash 0.5s linear infinite',
				}}
			/>
			<style>{`@keyframes chatEdgeDash { to { stroke-dashoffset: -9; } }`}</style>
			{label && (
				<foreignObject
					width={120}
					height={30}
					x={labelX - 60}
					y={labelY - 15}
					requiredExtensions="http://www.w3.org/1999/xhtml"
				>
					<div
						style={{
							display: 'flex',
							alignItems: 'center',
							justifyContent: 'center',
							width: '100%',
							height: '100%',
							fontSize: 11,
							fontWeight: 500,
							color: 'var(--color-text-primary, #334155)',
							background: 'rgba(255,255,255,0.75)',
							backdropFilter: 'blur(6px)',
							borderRadius: 6,
							border: '1px solid rgba(20,184,166,0.3)',
							padding: '2px 8px',
							whiteSpace: 'nowrap',
							overflow: 'hidden',
							textOverflow: 'ellipsis',
						}}
					>
						{label}
					</div>
				</foreignObject>
			)}
		</>
	);
};

export default React.memo(ChatEdgeAnimated);
