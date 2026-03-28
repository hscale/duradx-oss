import React from 'react';
import type { IntentMatchConfig, IntentRoute } from '../types';

interface Props {
	config: IntentMatchConfig;
	onChange: (config: IntentMatchConfig) => void;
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

const IntentMatchEditor: React.FC<Props> = ({ config, onChange }) => {
	const intents = config.intents ?? [];

	const updateIntent = (idx: number, patch: Partial<IntentRoute>) => {
		const next = intents.map((r, i) => (i === idx ? { ...r, ...patch } : r));
		onChange({ ...config, intents: next });
	};

	const removeIntent = (idx: number) => {
		onChange({ ...config, intents: intents.filter((_, i) => i !== idx) });
	};

	const addIntent = () => {
		onChange({ ...config, intents: [...intents, { intent: '' }] });
	};

	return (
		<div style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
			{intents.map((route, idx) => (
				<div key={idx} style={{ display: 'flex', gap: 6, alignItems: 'center' }}>
					<input
						type="text"
						style={{ ...inputStyle, flex: 2 }}
						value={route.intent}
						onChange={(e) => updateIntent(idx, { intent: e.target.value })}
						placeholder="Intent name"
					/>
					<input
						type="number"
						min={0}
						max={1}
						step={0.05}
						style={{ ...inputStyle, flex: 1 }}
						value={route.confidence ?? ''}
						onChange={(e) =>
							updateIntent(idx, {
								confidence: e.target.value ? Number(e.target.value) : undefined,
							})
						}
						placeholder="Conf."
					/>
					<button type="button" style={{ ...btnStyle, color: '#ef4444' }} onClick={() => removeIntent(idx)}>
						X
					</button>
				</div>
			))}

			<button type="button" style={btnStyle} onClick={addIntent}>
				+ Add Intent
			</button>

			<label style={{ fontSize: 12, fontWeight: 600 }}>
				Fallback Message
				<input
					type="text"
					style={{ ...inputStyle, marginTop: 4 }}
					value={config.fallbackMessage ?? ''}
					onChange={(e) => onChange({ ...config, fallbackMessage: e.target.value })}
					placeholder="Sorry, I didn't understand."
				/>
			</label>

			<div style={infoStyle}>Each intent creates an output handle + one fallback handle.</div>
		</div>
	);
};

export default React.memo(IntentMatchEditor);
