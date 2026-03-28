import React, { memo } from 'react';
import { Handle, Position } from '@xyflow/react';
import type { FlowNodeData } from '../serialization/flow-adapter';

const LoopNode = memo(function LoopNode({ data }: { id: string; data: FlowNodeData }) {
	const { label, icon, hasErrors, isSelected } = data;
	const cfg = data.config as any;
	const condition = cfg?.condition || 'while ...';
	const maxIter = cfg?.maxIterations || 100;
	const borderColor = hasErrors ? 'var(--wb-danger)' : isSelected ? 'var(--wb-accent)' : '#f97316';

	return (
		<div style={{ width: 240, cursor: 'grab', fontFamily: 'var(--wb-font-sans)', position: 'relative' }}>
			<div style={{ position: 'absolute', top: -8, right: -8, width: 32, height: 32, zIndex: 1 }}>
				<svg viewBox="0 0 32 32" fill="none" style={{ width: '100%', height: '100%', animation: 'spin-slow 8s linear infinite' }}>
					<circle cx="16" cy="16" r="13" stroke="#f97316" strokeWidth="2" strokeDasharray="6 3" opacity="0.3" />
					<path d="M16 6 L16 3 M16 3 L13 6 M16 3 L19 6" stroke="#f97316" strokeWidth="1.5" strokeLinecap="round" />
				</svg>
			</div>
			<div style={{ borderRadius: 20, border: `2px dashed ${borderColor}`, background: 'var(--wb-node-bg)', backdropFilter: 'blur(20px) saturate(1.8)', boxShadow: isSelected ? `0 0 0 3px ${borderColor}25, var(--wb-node-shadow-hover)` : 'var(--wb-node-shadow)', overflow: 'hidden', transition: 'border-color var(--wb-transition)' }}>
				<div style={{ height: 3, background: 'linear-gradient(90deg, #f97316, #f59e0b, #f97316)' }} />
				<div style={{ padding: '12px 14px', display: 'flex', alignItems: 'center', gap: 10 }}>
					<div style={{ width: 36, height: 36, borderRadius: '50%', background: 'rgba(249,115,22,0.1)', color: '#f97316', display: 'flex', alignItems: 'center', justifyContent: 'center', flexShrink: 0 }}>
						<svg width={18} height={18} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={2} strokeLinecap="round" strokeLinejoin="round"><path d={icon} /></svg>
					</div>
					<div style={{ flex: 1, minWidth: 0 }}>
						<div style={{ fontSize: 'var(--wb-font-size-md)', fontWeight: 600, color: 'var(--wb-text-primary)', overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>{label}</div>
						<div style={{ fontSize: 'var(--wb-font-size-xs)', fontFamily: 'var(--wb-font-mono)', color: 'var(--wb-text-muted)', marginTop: 2, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>{condition}</div>
					</div>
					<div style={{ flexShrink: 0, display: 'flex', alignItems: 'center', gap: 3, padding: '2px 7px', borderRadius: 8, background: 'rgba(249,115,22,0.08)', color: '#f97316', fontSize: 'var(--wb-font-size-xs)', fontWeight: 600 }}>
						<svg width={12} height={12} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={2}><path d="M4 4v5h.582m15.356 2A8.001 8.001 0 004.582 9m0 0H9m11 11v-5h-.581m0 0a8.003 8.003 0 01-15.357-2m15.357 2H15" /></svg>
						{maxIter}
					</div>
					{hasErrors && <div style={{ width: 8, height: 8, borderRadius: '50%', background: 'var(--wb-danger)', flexShrink: 0 }} />}
				</div>
			</div>
			<div style={{ display: 'flex', justifyContent: 'space-between', width: '100%', marginTop: 6, padding: '0 16px' }}>
				<span style={{ fontSize: 'var(--wb-font-size-xs)', fontWeight: 600, padding: '1px 8px', borderRadius: 6, background: 'rgba(249,115,22,0.1)', color: '#f97316' }}>Loop Body</span>
				<span style={{ fontSize: 'var(--wb-font-size-xs)', fontWeight: 600, padding: '1px 8px', borderRadius: 6, background: 'rgba(52,199,89,0.1)', color: 'var(--wb-success)' }}>Exit</span>
			</div>
			<Handle type="target" position={Position.Top} style={{ width: 10, height: 10, background: '#f97316', border: '2px solid var(--wb-handle-bg)', top: -5, borderRadius: '50%' }} />
			<Handle type="source" position={Position.Bottom} id="body" style={{ left: '30%', width: 10, height: 10, background: '#f97316', border: '2px solid var(--wb-handle-bg)', bottom: -5, borderRadius: '50%' }} />
			<Handle type="source" position={Position.Bottom} id="exit" style={{ left: '70%', width: 10, height: 10, background: 'var(--wb-success)', border: '2px solid var(--wb-handle-bg)', bottom: -5, borderRadius: '50%' }} />
			<Handle type="target" position={Position.Left} id="loop-back" style={{ width: 8, height: 8, background: '#f97316', border: '2px solid var(--wb-handle-bg)', borderRadius: '50%' }} />
		</div>
	);
});
export default LoopNode;
