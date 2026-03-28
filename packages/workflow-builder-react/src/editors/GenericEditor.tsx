import React, { useState, useEffect } from 'react';
import type { NodeConfig } from '../types';

interface Props {
	config: NodeConfig;
	onChange: (config: NodeConfig) => void;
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

const errorStyle: React.CSSProperties = {
	fontSize: 12, color: '#ef4444', marginTop: 4
};

export default function GenericEditor({ config, onChange }: Props) {
	const [raw, setRaw] = useState(() => JSON.stringify(config, null, 2));
	const [error, setError] = useState<string | null>(null);

	useEffect(() => {
		setRaw(JSON.stringify(config, null, 2));
		setError(null);
	}, [config]);

	const handleChange = (value: string) => {
		setRaw(value);
		try {
			const parsed = JSON.parse(value);
			setError(null);
			onChange(parsed);
		} catch (e) {
			setError((e as Error).message);
		}
	};

	return (
		<div>
			<div>
				<label style={labelStyle}>Raw JSON Config</label>
				<textarea
					style={{
						...inputStyle,
						minHeight: 200,
						resize: 'vertical',
						fontFamily: 'monospace',
						fontSize: 12,
						...(error ? { borderColor: '#ef4444' } : {})
					}}
					value={raw}
					onChange={e => handleChange(e.target.value)}
				/>
				{error && <div style={errorStyle}>Parse error: {error}</div>}
			</div>
		</div>
	);
}
