import React, { useState, useCallback } from 'react';

interface Props {
	config: Record<string, unknown>;
	onChange: (config: Record<string, unknown>) => void;
}

const inputStyle: React.CSSProperties = {
	width: '100%',
	padding: '7px 10px',
	borderRadius: 8,
	border: '1px solid var(--color-border)',
	background: 'var(--color-bg-primary)',
	color: 'var(--color-text-primary)',
	fontSize: 13,
	outline: 'none',
	fontFamily: 'monospace',
	resize: 'vertical',
};

const GenericEditor: React.FC<Props> = ({ config, onChange }) => {
	const [raw, setRaw] = useState(() => JSON.stringify(config, null, 2));
	const [error, setError] = useState<string | null>(null);

	const handleChange = useCallback(
		(e: React.ChangeEvent<HTMLTextAreaElement>) => {
			const value = e.target.value;
			setRaw(value);
			try {
				const parsed = JSON.parse(value);
				setError(null);
				onChange(parsed);
			} catch (err) {
				setError((err as Error).message);
			}
		},
		[onChange],
	);

	return (
		<div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
			<label style={{ fontSize: 12, fontWeight: 600 }}>Raw JSON Config</label>
			<textarea rows={10} style={inputStyle} value={raw} onChange={handleChange} />
			{error && (
				<div
					style={{
						padding: '6px 10px',
						borderRadius: 6,
						background: 'rgba(239,68,68,0.1)',
						border: '1px solid rgba(239,68,68,0.3)',
						fontSize: 11,
						color: '#ef4444',
					}}
				>
					{error}
				</div>
			)}
		</div>
	);
};

export default React.memo(GenericEditor);
