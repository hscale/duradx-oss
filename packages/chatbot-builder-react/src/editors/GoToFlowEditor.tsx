import React from 'react';
import type { GoToFlowConfig } from '../types';

interface Props {
	config: GoToFlowConfig;
	onChange: (config: GoToFlowConfig) => void;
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

const GoToFlowEditor: React.FC<Props> = ({ config, onChange }) => (
	<div style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
		<label style={{ fontSize: 12, fontWeight: 600 }}>
			Flow ID
			<input
				type="text"
				style={{ ...inputStyle, marginTop: 4 }}
				value={config.flowId}
				onChange={(e) => onChange({ ...config, flowId: e.target.value })}
				placeholder="flow-abc-123"
			/>
		</label>

		<label style={{ fontSize: 12, fontWeight: 600 }}>
			Flow Name
			<input
				type="text"
				style={{ ...inputStyle, marginTop: 4 }}
				value={config.flowName}
				onChange={(e) => onChange({ ...config, flowName: e.target.value })}
				placeholder="Welcome Flow"
			/>
		</label>
	</div>
);

export default React.memo(GoToFlowEditor);
