import React, { memo } from 'react';
import { Handle, Position } from '@xyflow/react';
import type { NodeProps } from '@xyflow/react';
import type { FlowNodeData } from '../serialization/flow-adapter';

interface IntentRoute {
	intent: string;
	confidence?: number;
}

const DIAMOND_SIZE = 160;

function IntentNode({ data }: NodeProps) {
	const { label, colorHex, config, hasErrors, isSelected } = data as FlowNodeData;

	const intents: IntentRoute[] = (config as any)?.intents ?? [];
	const borderColor = hasErrors ? '#ef4444' : isSelected ? '#3b82f6' : (colorHex || '#f59e0b');

	const outerStyle: React.CSSProperties = {
		width: DIAMOND_SIZE + 40,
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
		width: DIAMOND_SIZE * 0.7,
	};

	const labelStyle: React.CSSProperties = {
		fontWeight: 600,
		fontSize: 12,
		color: '#1e293b',
		marginBottom: 4,
	};

	const intentListStyle: React.CSSProperties = {
		fontSize: 10,
		color: '#64748b',
		lineHeight: 1.5,
	};

	const allHandles = [
		...intents.map((ir) => ({ id: `intent_${ir.intent}`, label: ir.intent })),
		{ id: 'fallback', label: 'fallback' },
	];

	return (
		<div style={outerStyle}>
			<Handle type="target" position={Position.Top} style={{ background: borderColor }} />

			<div style={diamondStyle}>
				<div style={innerStyle}>
					<div style={labelStyle}>{label}</div>
					<div style={intentListStyle}>
						{intents.map((ir) => ir.intent).join(', ') || 'No intents'}
					</div>
				</div>
			</div>

			{allHandles.map((h, i) => {
				const total = allHandles.length;
				const leftPercent = total === 1 ? 50 : ((i + 1) / (total + 1)) * 100;
				return (
					<Handle
						key={h.id}
						type="source"
						position={Position.Bottom}
						id={h.id}
						style={{
							left: `${leftPercent}%`,
							background: h.id === 'fallback' ? '#94a3b8' : (colorHex || '#f59e0b'),
						}}
					/>
				);
			})}
		</div>
	);
}

export default memo(IntentNode);
