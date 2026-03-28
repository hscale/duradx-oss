import React, { memo } from 'react';
import { Handle, Position } from '@xyflow/react';
import type { NodeProps } from '@xyflow/react';
import type { FlowNodeData } from '../serialization/flow-adapter';

function EndChatNode({ data }: NodeProps) {
	const { label, colorHex, config, hasErrors, isSelected } = data as FlowNodeData;

	const message: string = (config as any)?.message ?? '';
	const borderColor = hasErrors ? '#ef4444' : isSelected ? '#3b82f6' : (colorHex || '#ef4444');
	const accentColor = colorHex || '#ef4444';

	const containerStyle: React.CSSProperties = {
		background: 'rgba(255,255,255,0.85)',
		backdropFilter: 'blur(12px)',
		WebkitBackdropFilter: 'blur(12px)',
		borderRadius: 24,
		width: 200,
		border: `2px solid ${borderColor}`,
		boxShadow: isSelected
			? `0 0 0 2px ${borderColor}40, 0 4px 16px rgba(0,0,0,0.08)`
			: '0 2px 12px rgba(0,0,0,0.06)',
		padding: '14px 18px',
		display: 'flex',
		flexDirection: 'column',
		alignItems: 'center',
		gap: 6,
		position: 'relative',
	};

	const dotStyle: React.CSSProperties = {
		width: 8,
		height: 8,
		borderRadius: '50%',
		background: accentColor,
	};

	const labelStyle: React.CSSProperties = {
		fontWeight: 600,
		fontSize: 13,
		color: '#1e293b',
		textAlign: 'center',
	};

	const messageStyle: React.CSSProperties = {
		fontSize: 11,
		color: '#64748b',
		textAlign: 'center',
		lineHeight: 1.4,
	};

	return (
		<div style={containerStyle}>
			<Handle type="target" position={Position.Top} style={{ background: borderColor }} />

			<div style={dotStyle} />
			<div style={labelStyle}>{label}</div>
			{message && <div style={messageStyle}>{message}</div>}
		</div>
	);
}

export default memo(EndChatNode);
