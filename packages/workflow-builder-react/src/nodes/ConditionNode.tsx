import React, { memo } from 'react';
import { Handle, Position } from '@xyflow/react';
import type { FlowNodeData } from '../serialization/flow-adapter';

const ConditionNode = memo(function ConditionNode({ data }: { id: string; data: FlowNodeData }) {
	const { label, icon, hasErrors, isSelected } = data;
	const expression = (data.config as any)?.expression || 'if ...?';
	const borderColor = hasErrors ? 'var(--wb-danger)' : isSelected ? 'var(--wb-accent)' : '#f59e0b';

	return (
		<div style={{ width: 200, display: 'flex', flexDirection: 'column', alignItems: 'center', cursor: 'grab', fontFamily: 'var(--wb-font-sans)' }}>
			<div style={{ width: 72, height: 72, display: 'flex', alignItems: 'center', justifyContent: 'center' }}>
				<div style={{
					width: 56, height: 56, transform: 'rotate(45deg)', borderRadius: 12,
					border: `2px solid ${borderColor}`, background: 'var(--wb-node-bg)',
					backdropFilter: 'blur(20px) saturate(1.8)', WebkitBackdropFilter: 'blur(20px) saturate(1.8)',
					boxShadow: isSelected ? `0 0 0 3px ${borderColor}25, var(--wb-node-shadow-hover)` : 'var(--wb-node-shadow)',
					overflow: 'hidden', transition: 'border-color var(--wb-transition), box-shadow var(--wb-transition)',
				}}>
					<div style={{ width: '100%', height: '100%', transform: 'rotate(-45deg)', display: 'flex', alignItems: 'center', justifyContent: 'center' }}>
						<svg width={20} height={20} viewBox="0 0 24 24" fill="none" stroke="#f59e0b" strokeWidth={2} strokeLinecap="round" strokeLinejoin="round"><path d={icon} /></svg>
					</div>
				</div>
			</div>
			<div style={{ marginTop: 4, padding: '6px 14px', borderRadius: 'var(--wb-radius-md)', background: 'var(--wb-node-bg)', backdropFilter: 'blur(12px)', border: '1px solid rgba(245,158,11,0.15)', textAlign: 'center', maxWidth: '100%' }}>
				<div style={{ fontSize: 'var(--wb-font-size-md)', fontWeight: 600, color: 'var(--wb-text-primary)', overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>{label}</div>
				<div style={{ fontSize: 'var(--wb-font-size-xs)', fontFamily: 'var(--wb-font-mono)', color: 'var(--wb-text-muted)', marginTop: 2, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap', maxWidth: 170 }}>{expression}</div>
			</div>
			<div style={{ display: 'flex', justifyContent: 'space-between', width: '100%', marginTop: 6, padding: '0 10px' }}>
				<span style={{ fontSize: 'var(--wb-font-size-xs)', fontWeight: 600, padding: '1px 8px', borderRadius: 6, background: 'rgba(52,199,89,0.1)', color: 'var(--wb-success)' }}>True</span>
				<span style={{ fontSize: 'var(--wb-font-size-xs)', fontWeight: 600, padding: '1px 8px', borderRadius: 6, background: 'rgba(255,59,48,0.1)', color: 'var(--wb-danger)' }}>False</span>
			</div>
			{hasErrors && <div style={{ position: 'absolute', top: 0, right: '20%', width: 8, height: 8, borderRadius: '50%', background: 'var(--wb-danger)', animation: 'pulse-glow 2s infinite' }} />}
			<Handle type="target" position={Position.Top} style={{ width: 10, height: 10, background: '#f59e0b', border: '2px solid var(--wb-handle-bg)', top: -5, borderRadius: '50%' }} />
			<Handle type="source" position={Position.Bottom} id="true" style={{ left: '30%', width: 10, height: 10, background: 'var(--wb-success)', border: '2px solid var(--wb-handle-bg)', bottom: -5, borderRadius: '50%' }} />
			<Handle type="source" position={Position.Bottom} id="false" style={{ left: '70%', width: 10, height: 10, background: 'var(--wb-danger)', border: '2px solid var(--wb-handle-bg)', bottom: -5, borderRadius: '50%' }} />
		</div>
	);
});
export default ConditionNode;
