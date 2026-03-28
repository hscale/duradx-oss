import React from 'react';
import type { AskButtonsConfig, ButtonChoice } from '../types';

interface Props {
	config: AskButtonsConfig;
	onChange: (config: AskButtonsConfig) => void;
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
};

const btnStyle: React.CSSProperties = {
	padding: '5px 12px',
	borderRadius: 6,
	border: '1px solid var(--color-border)',
	background: 'var(--color-bg-primary)',
	color: 'var(--color-text-primary)',
	fontSize: 12,
	cursor: 'pointer',
};

const infoStyle: React.CSSProperties = {
	padding: '8px 10px',
	borderRadius: 8,
	background: 'rgba(124,58,237,0.08)',
	border: '1px solid rgba(124,58,237,0.2)',
	fontSize: 11,
	color: 'var(--color-text-secondary, #64748b)',
	lineHeight: 1.5,
};

const AskButtonsEditor: React.FC<Props> = ({ config, onChange }) => {
	const buttons = config.buttons ?? [];

	const updateButton = (idx: number, label: string) => {
		const next = buttons.map((b, i) => (i === idx ? { ...b, label } : b));
		onChange({ ...config, buttons: next });
	};

	const removeButton = (idx: number) => {
		onChange({ ...config, buttons: buttons.filter((_, i) => i !== idx) });
	};

	const addButton = () => {
		const btn: ButtonChoice = { id: crypto.randomUUID(), label: '' };
		onChange({ ...config, buttons: [...buttons, btn] });
	};

	return (
		<div style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
			<label style={{ fontSize: 12, fontWeight: 600 }}>
				Prompt
				<input
					type="text"
					style={{ ...inputStyle, marginTop: 4 }}
					value={config.prompt}
					onChange={(e) => onChange({ ...config, prompt: e.target.value })}
					placeholder="Choose an option:"
				/>
			</label>

			{buttons.map((btn, idx) => (
				<div key={btn.id} style={{ display: 'flex', gap: 6, alignItems: 'center' }}>
					<input
						type="text"
						style={{ ...inputStyle, flex: 1 }}
						value={btn.label}
						onChange={(e) => updateButton(idx, e.target.value)}
						placeholder={`Button ${idx + 1} label`}
					/>
					<button type="button" style={{ ...btnStyle, color: '#ef4444' }} onClick={() => removeButton(idx)}>
						X
					</button>
				</div>
			))}

			<button type="button" style={btnStyle} onClick={addButton}>
				+ Add Button
			</button>

			<div style={infoStyle}>Each button creates a separate output handle.</div>
		</div>
	);
};

export default React.memo(AskButtonsEditor);
