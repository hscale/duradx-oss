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

const SPARKLE_PATH = 'M12 2l2.09 6.26L20 10l-5.91 1.74L12 18l-2.09-6.26L4 10l5.91-1.74L12 2z';

function AIReplyNode({ data }: NodeProps) {
	const { label, colorHex, config, hasErrors, isSelected } = data as FlowNodeData;

	const model: string = (config as any)?.model ?? 'AI Model';
	const borderColor = hasErrors ? '#ef4444' : isSelected ? '#3b82f6' : (colorHex || '#a855f7');

	const containerStyle: React.CSSProperties = {
		...GLASS_BASE,
		border: `2px solid ${borderColor}`,
		boxShadow: isSelected
			? `0 0 0 2px ${borderColor}40, 0 4px 20px rgba(168,85,247,0.15)`
			: `0 0 12px rgba(168,85,247,0.1), 0 2px 12px rgba(0,0,0,0.06)`,
	};

	const accentBarStyle: React.CSSProperties = {
		height: 4,
		width: '100%',
		background: 'linear-gradient(90deg, #a855f7, #ec4899)',
	};

	const bodyStyle: React.CSSProperties = {
		padding: '10px 14px 14px',
		display: 'flex',
		flexDirection: 'column',
		gap: 8,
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
	};

	const subtitleStyle: React.CSSProperties = {
		fontSize: 10,
		color: '#94a3b8',
		fontWeight: 500,
		textTransform: 'uppercase',
		letterSpacing: '0.04em',
	};

	const badgeStyle: React.CSSProperties = {
		display: 'inline-flex',
		alignItems: 'center',
		gap: 4,
		padding: '3px 8px',
		borderRadius: 10,
		fontSize: 10,
		fontWeight: 600,
		background: 'linear-gradient(135deg, #a855f720, #ec489920)',
		color: '#a855f7',
		border: '1px solid #a855f730',
	};

	return (
		<div style={containerStyle}>
			<Handle type="target" position={Position.Top} style={{ background: borderColor }} />

			<div style={accentBarStyle} />

			<div style={bodyStyle}>
				<div style={headerStyle}>
					<svg
						width={20}
						height={20}
						viewBox="0 0 24 24"
						fill="#a855f7"
						stroke="none"
					>
						<path d={SPARKLE_PATH} />
					</svg>
					<div style={{ flex: 1, minWidth: 0 }}>
						<div style={labelStyle}>{label}</div>
						<div style={subtitleStyle}>aiReply</div>
					</div>
				</div>

				<div style={badgeStyle}>
					<svg width={12} height={12} viewBox="0 0 24 24" fill="#a855f7" stroke="none">
						<path d={SPARKLE_PATH} />
					</svg>
					{model}
				</div>
			</div>

			<Handle type="source" position={Position.Bottom} style={{ background: borderColor }} />
		</div>
	);
}

export default memo(AIReplyNode);
