import React, { memo } from 'react';
import { Handle, Position } from '@xyflow/react';
import type { FlowNodeData } from '../serialization/flow-adapter';
import { NODE_TYPE_REGISTRY } from '../constants';

const BuilderNode = memo(function BuilderNode({ data }: { id: string; data: FlowNodeData }) {
	const { label, stepType, colorHex, icon, hasErrors, isSelected } = data;
	const info = NODE_TYPE_REGISTRY[stepType as keyof typeof NODE_TYPE_REGISTRY];

	return (
		<div style={{
			width: 240,
			background: 'var(--wb-node-bg)',
			backdropFilter: 'blur(20px) saturate(1.8)',
			WebkitBackdropFilter: 'blur(20px) saturate(1.8)',
			borderRadius: 'var(--wb-node-radius)',
			border: `2px solid ${isSelected ? colorHex : 'var(--wb-node-border)'}`,
			boxShadow: isSelected
				? `0 0 0 3px ${colorHex}25, var(--wb-node-shadow-hover)`
				: 'var(--wb-node-shadow)',
			overflow: 'hidden',
			transition: 'border-color var(--wb-transition), box-shadow var(--wb-transition), transform var(--wb-transition)',
			cursor: 'grab',
			fontFamily: 'var(--wb-font-sans)',
		}}>
			{/* Accent bar */}
			<div style={{ height: 3, background: colorHex }} />

			<Handle type="target" position={Position.Top} style={{
				width: 'var(--wb-handle-size)', height: 'var(--wb-handle-size)',
				background: 'var(--wb-handle-bg)', border: `2px solid ${colorHex}`,
				top: -5, borderRadius: '50%',
			}} />

			<div style={{ padding: '14px 16px', display: 'flex', alignItems: 'center', gap: 12 }}>
				{/* Icon */}
				<div style={{
					width: 36, height: 36, borderRadius: 10,
					background: `${colorHex}12`, display: 'flex',
					alignItems: 'center', justifyContent: 'center', flexShrink: 0,
				}}>
					<svg width={18} height={18} viewBox="0 0 24 24" fill="none" stroke={colorHex} strokeWidth={2} strokeLinecap="round" strokeLinejoin="round">
						<path d={icon} />
					</svg>
				</div>

				<div style={{ minWidth: 0, flex: 1 }}>
					<div style={{
						fontSize: 'var(--wb-font-size-md)', fontWeight: 600,
						color: 'var(--wb-text-primary)',
						whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis',
						letterSpacing: '-0.01em',
					}}>
						{label}
					</div>
					<div style={{
						fontSize: 'var(--wb-font-size-xs)', color: 'var(--wb-text-muted)',
						marginTop: 2, textTransform: 'capitalize', letterSpacing: '0.02em',
					}}>
						{info?.label ?? stepType}
					</div>
				</div>

				{hasErrors && (
					<div style={{
						width: 8, height: 8, borderRadius: '50%',
						background: 'var(--wb-danger)', flexShrink: 0,
						boxShadow: '0 0 0 3px rgba(255,59,48,0.2)',
						animation: 'pulse-glow 2s infinite',
					}} />
				)}
			</div>

			<Handle type="source" position={Position.Bottom} style={{
				width: 'var(--wb-handle-size)', height: 'var(--wb-handle-size)',
				background: 'var(--wb-handle-bg)', border: `2px solid ${colorHex}`,
				bottom: -5, borderRadius: '50%',
			}} />
		</div>
	);
});

export default BuilderNode;
