import React from 'react';
import type { HandoffConfig } from '../types';

interface Props {
	config: HandoffConfig;
	onChange: (config: HandoffConfig) => void;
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

const HandoffEditor: React.FC<Props> = ({ config, onChange }) => (
	<div style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
		<label style={{ fontSize: 12, fontWeight: 600 }}>
			Department
			<input
				type="text"
				style={{ ...inputStyle, marginTop: 4 }}
				value={config.department ?? ''}
				onChange={(e) => onChange({ ...config, department: e.target.value })}
				placeholder="support"
			/>
		</label>

		<label style={{ fontSize: 12, fontWeight: 600 }}>
			Message
			<textarea
				rows={3}
				style={{ ...inputStyle, marginTop: 4, resize: 'vertical' }}
				value={config.message ?? ''}
				onChange={(e) => onChange({ ...config, message: e.target.value })}
				placeholder="Transferring you to a live agent..."
			/>
		</label>
	</div>
);

export default React.memo(HandoffEditor);
