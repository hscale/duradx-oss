import React from 'react';
import type { SignalConfig } from '../types';

interface Props {
	config: SignalConfig;
	onChange: (config: SignalConfig) => void;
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

export default function SignalEditor({ config, onChange }: Props) {
	return (
		<div>
			<div style={fieldStyle}>
				<label style={labelStyle}>Signal Name</label>
				<input
					style={inputStyle}
					value={config.signalName}
					onChange={e => onChange({ ...config, signalName: e.target.value })}
					placeholder="e.g. approval-received"
				/>
			</div>
			<div style={fieldStyle}>
				<label style={labelStyle}>Direction</label>
				<div style={toggleContainerStyle}>
					<button
						type="button"
						style={toggleBtnStyle(config.direction === 'receive')}
						onClick={() => onChange({ ...config, direction: 'receive', payload: undefined })}
					>
						Receive
					</button>
					<button
						type="button"
						style={toggleBtnStyle(config.direction === 'send')}
						onClick={() => onChange({ ...config, direction: 'send' })}
					>
						Send
					</button>
				</div>
			</div>
			{config.direction === 'send' && (
				<div style={fieldStyle}>
					<label style={labelStyle}>Payload</label>
					<textarea
						style={{ ...inputStyle, minHeight: 80, resize: 'vertical' }}
						value={config.payload ?? ''}
						onChange={e => onChange({ ...config, payload: e.target.value || undefined })}
						placeholder='{"approved": true}'
					/>
				</div>
			)}
		</div>
	);
}
