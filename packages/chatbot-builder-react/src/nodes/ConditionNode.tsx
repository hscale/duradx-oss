import React, { memo } from 'react';
import { Handle, Position } from '@xyflow/react';
import type { NodeProps } from '@xyflow/react';
import type { FlowNodeData } from '../serialization/flow-adapter';

const DIAMOND_SIZE = 150;

function ConditionNode({ data }: NodeProps) {
	const { label, colorHex, config, hasErrors, isSelected } = data as FlowNodeData;

	const expression: string = (config as any)?.expression ?? '';
	const borderColor = hasErrors ? '#ef4444' : isSelected ? '#3b82f6' : (colorHex || '#6366f1');

	const outerStyle: React.CSSProperties = {
		width: DIAMOND_SIZE + 60,
		display: 'flex',
		flexDirection: 'column',
		alignItems: 'center',
		position: 'relative',
	};

	const diamondStyle: React.CSSProperties = {
		width: DIAMOND_SIZE,
		height: DIAMOND_SIZE,
		transform: 'rotate(45deg)',
		background: 'rgba(255,255,255,0.85)',
		backdropFilter: 'blur(12px)',
		WebkitBackdropFilter: 'blur(12px)',
		border: `2px solid ${borderColor}`,
		borderRadius: 16,
		boxShadow: isSelected
			? `0 0 0 2px ${borderColor}40, 0 4px 16px rgba(0,0,0,0.08)`
			: '0 2px 12px rgba(0,0,0,0.06)',
		display: 'flex',
		alignItems: 'center',
		justifyContent: 'center',
	};

	const innerStyle: React.CSSProperties = {
		transform: 'rotate(-45deg)',
		textAlign: 'center',
		padding: 8,
		width: DIAMOND_SIZE * 0.65,
	};

	const labelStyle: React.CSSProperties = {
		fontWeight: 600,
		fontSize: 12,
		color: '#1e293b',
		marginBottom: 4,
	};

	const expressionStyle: React.CSSProperties = {
		fontSize: 10,
		color: '#64748b',
		fontFamily: 'monospace',
		wordBreak: 'break-all',
		lineHeight: 1.3,
	};

	const handleLabelStyle = (color: string): React.CSSProperties => ({
		position: 'absolute',
		bottom: -18,
		fontSize: 9,
		fontWeight: 600,
		color,
	});

	return (
		<div style={outerStyle}>
			<Handle type="target" position={Position.Top} style={{ background: borderColor }} />

			<div style={diamondStyle}>
				<div style={innerStyle}>
					<div style={labelStyle}>{label}</div>
					{expression && <div style={expressionStyle}>{expression}</div>}
				</div>
			</div>

			{/* True handle — left:30% */}
			<Handle
				type="source"
				position={Position.Bottom}
				id="true"
				style={{ left: '30%', background: '#22c55e' }}
			/>
			<span style={{ ...handleLabelStyle('#22c55e'), left: '24%' }}>True</span>

			{/* False handle — left:70% */}
			<Handle
				type="source"
				position={Position.Bottom}
				id="false"
				style={{ left: '70%', background: '#ef4444' }}
			/>
			<span style={{ ...handleLabelStyle('#ef4444'), left: '63%' }}>False</span>
		</div>
	);
}

export default memo(ConditionNode);
