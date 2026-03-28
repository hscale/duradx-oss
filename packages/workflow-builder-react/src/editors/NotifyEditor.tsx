import React from 'react';
import type { NotifyConfig } from '../types';

interface Props {
	config: NotifyConfig;
	onChange: (config: NotifyConfig) => void;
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

const CHANNELS = ['email', 'slack', 'webhook'] as const;

export default function NotifyEditor({ config, onChange }: Props) {
	return (
		<div>
			<div style={fieldStyle}>
				<label style={labelStyle}>Channel</label>
				<select
					style={inputStyle}
					value={config.channel}
					onChange={e => onChange({ ...config, channel: e.target.value as NotifyConfig['channel'] })}
				>
					{CHANNELS.map(ch => (
						<option key={ch} value={ch}>{ch.charAt(0).toUpperCase() + ch.slice(1)}</option>
					))}
				</select>
			</div>
			<div style={fieldStyle}>
				<label style={labelStyle}>Target</label>
				<input
					style={inputStyle}
					value={config.target}
					onChange={e => onChange({ ...config, target: e.target.value })}
					placeholder={
						config.channel === 'email' ? 'user@example.com'
						: config.channel === 'slack' ? '#channel or @user'
						: 'https://hooks.example.com/...'
					}
				/>
			</div>
			<div style={fieldStyle}>
				<label style={labelStyle}>Message</label>
				<textarea
					style={{ ...inputStyle, minHeight: 80, resize: 'vertical' }}
					value={config.message}
					onChange={e => onChange({ ...config, message: e.target.value })}
					placeholder="Notification message..."
				/>
			</div>
		</div>
	);
}
