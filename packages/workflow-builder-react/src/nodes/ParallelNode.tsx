import React, { memo } from 'react';
import { Handle, Position } from '@xyflow/react';
import type { FlowNodeData } from '../serialization/flow-adapter';

const ParallelNode = memo(function ParallelNode({ data }: { id: string; data: FlowNodeData }) {
	const { label, icon, isSelected } = data;
	const cfg = data.config as any;
	const branchCount = cfg?.branches?.length || 0;
	const waitAll = cfg?.waitAll !== false;
	const borderColor = isSelected ? 'var(--wb-accent)' : '#a855f7';

	return (
		<div style={{ width: 260, display: 'flex', flexDirection: 'column', alignItems: 'center', cursor: 'grab', fontFamily: 'var(--wb-font-sans)' }}>
			<div style={{ display: 'flex', flexDirection: 'column', alignItems: 'center', gap: 2, width: '100%' }}>
				<div style={{ width: '80%', height: 2, background: 'linear-gradient(90deg, transparent, #a855f7, transparent)', borderRadius: 1 }} />
				<div style={{ display: 'flex', justifyContent: 'space-around', width: '80%' }}>
					{[0,1,2].map(i => <span key={i} style={{ width: 5, height: 5, borderRadius: '50%', background: '#a855f7', opacity: 0.5 }} />)}
				</div>
			</div>
			<div style={{ width: '100%', margin: '4px 0', borderRadius: 'var(--wb-node-radius)', border: `2px solid ${borderColor}`, background: 'var(--wb-node-bg)', backdropFilter: 'blur(20px) saturate(1.8)', overflow: 'hidden', boxShadow: isSelected ? `0 0 0 3px ${borderColor}25, var(--wb-node-shadow-hover)` : 'var(--wb-node-shadow)', transition: 'border-color var(--wb-transition)' }}>
				<div style={{ height: 3, background: 'linear-gradient(90deg, #a855f7, #6366f1, #a855f7)' }} />
				<div style={{ padding: '12px 16px', display: 'flex', alignItems: 'center', gap: 12 }}>
					<div style={{ width: 36, height: 36, borderRadius: 10, background: 'rgba(168,85,247,0.1)', color: '#a855f7', display: 'flex', alignItems: 'center', justifyContent: 'center', flexShrink: 0 }}>
						<svg width={18} height={18} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={2} strokeLinecap="round" strokeLinejoin="round"><path d={icon} /></svg>
					</div>
					<div style={{ flex: 1, minWidth: 0 }}>
						<div style={{ fontSize: 'var(--wb-font-size-md)', fontWeight: 600, color: 'var(--wb-text-primary)', overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>{label}</div>
						<div style={{ display: 'flex', gap: 4, marginTop: 4 }}>
							{branchCount > 0 && <span style={{ fontSize: 'var(--wb-font-size-xs)', fontWeight: 500, padding: '1px 6px', borderRadius: 5, background: 'rgba(168,85,247,0.08)', color: '#a855f7' }}>{branchCount} branches</span>}
							<span style={{ fontSize: 'var(--wb-font-size-xs)', fontWeight: 500, padding: '1px 6px', borderRadius: 5, background: 'rgba(99,102,241,0.08)', color: '#6366f1' }}>{waitAll ? 'Wait All' : 'First Wins'}</span>
						</div>
					</div>
				</div>
			</div>
			<div style={{ display: 'flex', flexDirection: 'column', alignItems: 'center', gap: 2, width: '100%' }}>
				<div style={{ display: 'flex', justifyContent: 'space-around', width: '80%' }}>
					{[0,1,2].map(i => <span key={i} style={{ width: 5, height: 5, borderRadius: '50%', background: '#a855f7', opacity: 0.5 }} />)}
				</div>
				<div style={{ width: '80%', height: 2, background: 'linear-gradient(90deg, transparent, #a855f7, transparent)', borderRadius: 1 }} />
			</div>
			<Handle type="target" position={Position.Top} style={{ width: 10, height: 10, background: '#a855f7', border: '2px solid var(--wb-handle-bg)', top: -5, borderRadius: '50%' }} />
			<Handle type="source" position={Position.Bottom} id="branch-0" style={{ left: '20%', width: 8, height: 8, background: '#a855f7', border: '2px solid var(--wb-handle-bg)', bottom: -5, borderRadius: '50%' }} />
			<Handle type="source" position={Position.Bottom} id="branch-1" style={{ left: '50%', width: 8, height: 8, background: '#a855f7', border: '2px solid var(--wb-handle-bg)', bottom: -5, borderRadius: '50%' }} />
			<Handle type="source" position={Position.Bottom} id="branch-2" style={{ left: '80%', width: 8, height: 8, background: '#a855f7', border: '2px solid var(--wb-handle-bg)', bottom: -5, borderRadius: '50%' }} />
		</div>
	);
});
export default ParallelNode;
