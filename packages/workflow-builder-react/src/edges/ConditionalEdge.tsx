import React from 'react';
import { BaseEdge, getBezierPath, type EdgeProps } from '@xyflow/react';

const ConditionalEdge = React.memo(function ConditionalEdge(props: EdgeProps) {
	const { id, sourceX, sourceY, targetX, targetY, sourcePosition, targetPosition, label, selected } = props;
	const [path, labelX, labelY] = getBezierPath({ sourceX, sourceY, targetX, targetY, sourcePosition, targetPosition });

	return (
		<>
			<BaseEdge id={id} path={path} style={{
				stroke: selected ? 'var(--wb-accent)' : 'var(--wb-warning)',
				strokeWidth: selected ? 2.5 : 1.5,
				strokeDasharray: '6 3',
				transition: 'stroke var(--wb-transition)',
			}} />
			{label && (
				<foreignObject x={labelX - 50} y={labelY - 12} width={100} height={24} style={{ pointerEvents: 'none' }}>
					<div style={{
						fontSize: 'var(--wb-font-size-xs)', fontWeight: 600,
						color: '#92400e', background: 'rgba(254,243,199,0.85)',
						backdropFilter: 'blur(8px)', border: '1px solid rgba(245,158,11,0.2)',
						borderRadius: 6, padding: '2px 8px', textAlign: 'center',
						whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis',
					}}>
						{label as string}
					</div>
				</foreignObject>
			)}
		</>
	);
});

export default ConditionalEdge;
