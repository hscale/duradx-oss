import React from 'react';
import type { ParallelConfig } from '../types';

interface Props {
	config: ParallelConfig;
	onChange: (config: ParallelConfig) => void;
}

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

const toggleContainerStyle: React.CSSProperties = {
	display: 'flex', gap: 0, borderRadius: 8, overflow: 'hidden',
	border: '1px solid var(--color-border)'
};

const toggleBtnStyle = (active: boolean): React.CSSProperties => ({
	flex: 1, padding: '7px 10px', fontSize: 13, fontFamily: 'inherit',
	border: 'none', cursor: 'pointer', fontWeight: active ? 600 : 400,
	background: active ? 'var(--color-accent, #3b82f6)' : 'var(--color-bg-primary)',
	color: active ? '#fff' : 'var(--color-text-primary)',
	transition: 'background 0.15s, color 0.15s'
});

export default function ParallelEditor({ config, onChange }: Props) {
	return (
		<div>
			<div style={fieldStyle}>
				<label style={labelStyle}>Execution Mode</label>
				<div style={toggleContainerStyle}>
					<button
						type="button"
						style={toggleBtnStyle(config.waitAll)}
						onClick={() => onChange({ ...config, waitAll: true })}
					>
						Wait All
					</button>
					<button
						type="button"
						style={toggleBtnStyle(!config.waitAll)}
						onClick={() => onChange({ ...config, waitAll: false })}
					>
						First Wins
					</button>
				</div>
			</div>
			<div style={infoBoxStyle}>
				<div style={{ marginBottom: 2, fontWeight: 500 }}>Branch Handles</div>
				<div>Each parallel branch uses a separate output handle (branch-0, branch-1, branch-2, etc.). Connect each handle to the first step of that branch.</div>
			</div>
		</div>
	);
}
