import React from 'react';
import type { LoopConfig } from '../types';

interface Props {
	config: LoopConfig;
	onChange: (config: LoopConfig) => void;
}

const inputStyle: React.CSSProperties = {
	width: '100%', padding: '7px 10px', borderRadius: 8,
	border: '1px solid var(--color-border)', background: 'var(--color-bg-primary)',
	color: 'var(--color-text-primary)', fontSize: 13, outline: 'none', fontFamily: 'inherit'
};

const labelStyle: React.CSSProperties = {
	display: 'block', fontSize: 12, fontWeight: 500,
	color: 'var(--color-text-secondary)', marginBottom: 4
};

const fieldStyle: React.CSSProperties = { marginBottom: 12 };

const infoBoxStyle: React.CSSProperties = {
	padding: '10px 12px', borderRadius: 8,
	background: 'var(--color-bg-secondary, #f5f5f5)',
	border: '1px solid var(--color-border)',
	fontSize: 12, lineHeight: 1.6
};

const dotStyle = (color: string, dashed?: boolean): React.CSSProperties => ({
	display: 'inline-block', width: 8, height: 8, borderRadius: '50%',
	background: dashed ? 'transparent' : color,
	border: dashed ? `2px dashed ${color}` : 'none',
	marginRight: 6, verticalAlign: 'middle'
});

export default function LoopEditor({ config, onChange }: Props) {
	return (
		<div>
			<div style={fieldStyle}>
				<label style={labelStyle}>Condition</label>
				<textarea
					style={{ ...inputStyle, minHeight: 60, resize: 'vertical' }}
					value={config.condition}
					onChange={e => onChange({ ...config, condition: e.target.value })}
					placeholder="e.g. index < items.length"
				/>
			</div>
			<div style={fieldStyle}>
				<label style={labelStyle}>Max Iterations</label>
				<input
					style={inputStyle}
					type="number"
					value={config.maxIterations}
					onChange={e => onChange({ ...config, maxIterations: Number(e.target.value) || 0 })}
					placeholder="100"
				/>
			</div>
			<div style={infoBoxStyle}>
				<div style={{ marginBottom: 2, fontWeight: 500 }}>Handle Colors</div>
				<div style={{ marginBottom: 2 }}>
					<span style={dotStyle('#f97316')} />
					Orange — loop body (first step inside loop)
				</div>
				<div style={{ marginBottom: 2 }}>
					<span style={dotStyle('#22c55e')} />
					Green — exit (condition false, continue after loop)
				</div>
				<div>
					<span style={dotStyle('#a855f7', true)} />
					Dashed — loop-back (last body step back to loop)
				</div>
			</div>
		</div>
	);
}
