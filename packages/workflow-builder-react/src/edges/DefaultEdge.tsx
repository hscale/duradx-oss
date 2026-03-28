import React from 'react';
import { BaseEdge, getBezierPath, type EdgeProps } from '@xyflow/react';

const DefaultEdge = React.memo(function DefaultEdge(props: EdgeProps) {
	const { id, sourceX, sourceY, targetX, targetY, sourcePosition, targetPosition, label, selected } = props;
	const [path, labelX, labelY] = getBezierPath({ sourceX, sourceY, targetX, targetY, sourcePosition, targetPosition });

	return (
		<>
			<BaseEdge id={id} path={path} style={{
				stroke: selected ? 'var(--wb-accent)' : 'var(--wb-text-muted)',
				strokeWidth: selected ? 2.5 : 1.5,
				transition: 'stroke var(--wb-transition)',
			}} />
			{label && (
				<foreignObject x={labelX - 40} y={labelY - 12} width={80} height={24} style={{ pointerEvents: 'none' }}>
					<div style={{
						fontSize: 'var(--wb-font-size-xs)', fontWeight: 500,
						color: 'var(--wb-text-secondary)', background: 'var(--wb-bg-glass-thick)',
						backdropFilter: 'blur(8px)', borderRadius: 6,
						padding: '2px 8px', textAlign: 'center',
						whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis',
					}}>
						{label as string}
					</div>
				</foreignObject>
			)}
		</>
	);
});

export default DefaultEdge;
