import React, { memo } from 'react';
import { Handle, Position } from '@xyflow/react';
import type { NodeProps } from '@xyflow/react';
import type { FlowNodeData } from '../serialization/flow-adapter';

interface ButtonChoice {
	id: string;
	label: string;
	value?: string;
}

const GLASS_BASE: React.CSSProperties = {
	background: 'rgba(255,255,255,0.85)',
	backdropFilter: 'blur(12px)',
	WebkitBackdropFilter: 'blur(12px)',
	borderRadius: 16,
	width: 240,
	padding: 0,
	overflow: 'hidden',
	position: 'relative',
};

function ButtonsNode({ data }: NodeProps) {
	const { label, colorHex, config, icon, hasErrors, isSelected } = data as FlowNodeData;

	const buttons: ButtonChoice[] = (config as any)?.buttons ?? [];
	const prompt: string = (config as any)?.prompt ?? '';

	const borderColor = hasErrors ? '#ef4444' : isSelected ? '#3b82f6' : (colorHex || '#8b5cf6');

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
		background: colorHex || '#8b5cf6',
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

	const promptStyle: React.CSSProperties = {
		fontSize: 11,
		color: '#64748b',
		lineHeight: 1.4,
	};

	const pillStyle: React.CSSProperties = {
		display: 'inline-flex',
		alignItems: 'center',
		padding: '4px 10px',
		borderRadius: 20,
		fontSize: 11,
		fontWeight: 500,
		background: `${colorHex || '#8b5cf6'}18`,
		color: colorHex || '#8b5cf6',
		border: `1px solid ${colorHex || '#8b5cf6'}30`,
	};

	const pillContainerStyle: React.CSSProperties = {
		display: 'flex',
		flexWrap: 'wrap',
		gap: 6,
		marginBottom: buttons.length > 0 ? 8 : 0,
	};

	return (
		<div style={containerStyle}>
			<Handle type="target" position={Position.Top} style={{ background: borderColor }} />

			<div style={accentBarStyle} />

			<div style={bodyStyle}>
				<div style={headerStyle}>
					{icon && (
						<svg
							width={20}
							height={20}
							viewBox="0 0 24 24"
							fill="none"
							stroke={colorHex || '#8b5cf6'}
							strokeWidth={2}
							strokeLinecap="round"
							strokeLinejoin="round"
						>
							<path d={icon} />
						</svg>
					)}
					<div style={labelStyle}>{label}</div>
				</div>

				{prompt && <div style={promptStyle}>{prompt}</div>}

				<div style={pillContainerStyle}>
					{buttons.map((btn) => (
						<span key={btn.id} style={pillStyle}>
							{btn.label}
						</span>
					))}
				</div>
			</div>

			{buttons.map((btn, i) => {
				const total = buttons.length;
				const leftPercent = total === 1 ? 50 : ((i + 1) / (total + 1)) * 100;
				return (
					<Handle
						key={btn.id}
						type="source"
						position={Position.Bottom}
						id={`btn_${btn.id}`}
						style={{
							left: `${leftPercent}%`,
							background: colorHex || '#8b5cf6',
						}}
					/>
				);
			})}
		</div>
	);
}

export default memo(ButtonsNode);
