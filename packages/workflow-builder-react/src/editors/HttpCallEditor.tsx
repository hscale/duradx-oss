import React from 'react';
import type { HttpCallConfig } from '../types';

interface Props {
	config: HttpCallConfig;
	onChange: (config: HttpCallConfig) => void;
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

const METHODS = ['GET', 'POST', 'PUT', 'PATCH', 'DELETE'] as const;

export default function HttpCallEditor({ config, onChange }: Props) {
	const headersStr = config.headers ? JSON.stringify(config.headers, null, 2) : '';

	const handleHeaders = (value: string) => {
		try {
			const parsed = value.trim() ? JSON.parse(value) : undefined;
			onChange({ ...config, headers: parsed });
		} catch {
			// Allow typing invalid JSON; only update on valid parse
		}
	};

	return (
		<div>
			<div style={fieldStyle}>
				<label style={labelStyle}>Method</label>
				<select
					style={inputStyle}
					value={config.method}
					onChange={e => onChange({ ...config, method: e.target.value as HttpCallConfig['method'] })}
				>
					{METHODS.map(m => <option key={m} value={m}>{m}</option>)}
				</select>
			</div>
			<div style={fieldStyle}>
				<label style={labelStyle}>URL</label>
				<input
					style={inputStyle}
					value={config.url}
					onChange={e => onChange({ ...config, url: e.target.value })}
					placeholder="https://api.example.com/endpoint"
				/>
			</div>
			<div style={fieldStyle}>
				<label style={labelStyle}>Headers (JSON)</label>
				<textarea
					style={{ ...inputStyle, minHeight: 60, resize: 'vertical' }}
					defaultValue={headersStr}
					onBlur={e => handleHeaders(e.target.value)}
					placeholder='{"Content-Type": "application/json"}'
				/>
			</div>
			{config.method !== 'GET' && (
				<div style={fieldStyle}>
					<label style={labelStyle}>Body</label>
					<textarea
						style={{ ...inputStyle, minHeight: 80, resize: 'vertical' }}
						value={config.body ?? ''}
						onChange={e => onChange({ ...config, body: e.target.value || undefined })}
						placeholder="Request body..."
					/>
				</div>
			)}
			<div style={fieldStyle}>
				<label style={labelStyle}>Timeout (seconds)</label>
				<input
					style={inputStyle}
					type="number"
					value={config.timeout ?? ''}
					onChange={e => onChange({ ...config, timeout: e.target.value ? Number(e.target.value) : undefined })}
					placeholder="30"
				/>
			</div>
		</div>
	);
}
