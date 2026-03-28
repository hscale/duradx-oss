import React, { memo } from 'react';
import { Handle, Position } from '@xyflow/react';
import type { NodeProps } from '@xyflow/react';
import type { FlowNodeData } from '../serialization/flow-adapter';

const GLASS_BASE: React.CSSProperties = {
	background: 'rgba(255,255,255,0.85)',
	backdropFilter: 'blur(12px)',
	WebkitBackdropFilter: 'blur(12px)',
	borderRadius: 16,
	width: 220,
	padding: 0,
	overflow: 'hidden',
	position: 'relative',
};

const ICON_SIZE = 22;

function ChatNode({ data }: NodeProps) {
	const { label, nodeType, icon, colorHex, config, hasErrors, isSelected } = data as FlowNodeData;

	const borderColor = hasErrors ? '#ef4444' : isSelected ? '#3b82f6' : (colorHex || '#94a3b8');

	const containerStyle: React.CSSProperties = {
		...GLASS_BASE,
		border: `2px solid ${borderColor}`,
		boxShadow: isSelected
			? `0 0 0 2px ${borderColor}40, 0 4px 16px rgba(0,0,0,0.08)`
			: '0 2px 12px rgba(0,0,0,0.06)',
	};

	const accentBarStyle: React.CSSProperties = {
		height: 4,
		width: '100%',
		background: colorHex || '#6366f1',
		borderRadius: '16px 16px 0 0',
	};

	const bodyStyle: React.CSSProperties = {
		padding: '10px 14px 14px',
		display: 'flex',
		flexDirection: 'column',
		gap: 6,
	};

	const headerStyle: React.CSSProperties = {
		display: 'flex',
		alignItems: 'center',
		gap: 8,
	};

	const labelStyle: React.CSSProperties = {
		fontWeight: 600,
		fontSize: 13,
		color: '#1e293b',
		lineHeight: 1.3,
		overflow: 'hidden',
		textOverflow: 'ellipsis',
		whiteSpace: 'nowrap',
	};

	const subtitleStyle: React.CSSProperties = {
		fontSize: 10,
		color: '#94a3b8',
		fontWeight: 500,
		textTransform: 'uppercase',
		letterSpacing: '0.04em',
	};

	const bubbleStyle: React.CSSProperties = {
		background: '#f1f5f9',
		borderRadius: '12px 12px 12px 2px',
		padding: '6px 10px',
		fontSize: 11,
		color: '#475569',
		maxWidth: '85%',
		lineHeight: 1.4,
		marginTop: 2,
	};

	const previewText =
		nodeType === 'sendMessage' && (config as any)?.text
			? (config as any).text.slice(0, 40) + ((config as any).text.length > 40 ? '...' : '')
			: null;

	return (
		<div style={containerStyle}>
			<Handle type="target" position={Position.Top} style={{ background: borderColor }} />

			<div style={accentBarStyle} />

			<div style={bodyStyle}>
				<div style={headerStyle}>
					{icon && (
						<svg
							width={ICON_SIZE}
							height={ICON_SIZE}
							viewBox="0 0 24 24"
							fill="none"
							stroke={colorHex || '#6366f1'}
							strokeWidth={2}
							strokeLinecap="round"
							strokeLinejoin="round"
						>
							<path d={icon} />
						</svg>
					)}
					<div style={{ flex: 1, minWidth: 0 }}>
						<div style={labelStyle}>{label}</div>
						<div style={subtitleStyle}>{nodeType}</div>
					</div>
				</div>

				{previewText && <div style={bubbleStyle}>{previewText}</div>}
			</div>

			<Handle type="source" position={Position.Bottom} style={{ background: borderColor }} />
		</div>
	);
}

export default memo(ChatNode);
