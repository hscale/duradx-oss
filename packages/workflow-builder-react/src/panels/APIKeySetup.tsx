import React, { useState } from 'react';
import { useChatStore } from '../store/chat-store';

const styles = {
	container: {
		display: 'flex',
		flexDirection: 'column' as const,
		alignItems: 'center',
		justifyContent: 'center',
		height: '100%',
		padding: '32px 24px',
		textAlign: 'center' as const,
		color: 'var(--color-text-primary)',
	},
	configured: {
		display: 'flex',
		alignItems: 'center',
		gap: '10px',
		padding: '12px 16px',
		borderRadius: '10px',
		border: '1px solid var(--color-border)',
		background: 'var(--color-bg-primary)',
		width: '100%',
		boxSizing: 'border-box' as const,
	},
	checkIcon: {
		color: '#22c55e',
		flexShrink: 0,
	},
	configuredText: {
		flex: 1,
		textAlign: 'left' as const,
	},
	configuredLabel: {
		fontSize: '13px',
		fontWeight: 500,
	},
	maskedKey: {
		fontSize: '12px',
		fontFamily: 'var(--duradx-font-code)',
		opacity: 0.5,
	},
	removeBtn: {
		padding: '6px 12px',
		borderRadius: '6px',
		border: '1px solid rgba(239,68,68,0.3)',
		background: 'transparent',
		color: '#ef4444',
		cursor: 'pointer',
		fontSize: '12px',
		fontWeight: 500,
	},
	heroIcon: {
		width: '56px',
		height: '56px',
		borderRadius: '16px',
		background: 'var(--duradx-primary, #8b5cf6)' + '20',
		display: 'flex',
		alignItems: 'center',
		justifyContent: 'center',
		marginBottom: '16px',
	},
	title: {
		fontSize: '18px',
		fontWeight: 700,
		marginBottom: '6px',
	},
	subtitle: {
		fontSize: '13px',
		opacity: 0.5,
		marginBottom: '24px',
		maxWidth: '260px',
		lineHeight: 1.5,
	},
	inputWrapper: {
		position: 'relative' as const,
		width: '100%',
		maxWidth: '320px',
		marginBottom: '12px',
	},
	input: {
		width: '100%',
		padding: '10px 40px 10px 14px',
		border: '1px solid var(--color-border)',
		borderRadius: '8px',
		background: 'var(--color-bg-primary)',
		color: 'var(--color-text-primary)',
		fontSize: '13px',
		fontFamily: 'var(--duradx-font-code)',
		boxSizing: 'border-box' as const,
		outline: 'none',
	},
	toggleBtn: {
		position: 'absolute' as const,
		right: '8px',
		top: '50%',
		transform: 'translateY(-50%)',
		background: 'transparent',
		border: 'none',
		color: 'var(--color-text-primary)',
		cursor: 'pointer',
		opacity: 0.5,
		padding: '4px',
	},
	saveBtn: {
		padding: '10px 24px',
		borderRadius: '8px',
		border: 'none',
		background: 'var(--duradx-primary, #8b5cf6)',
		color: '#fff',
		cursor: 'pointer',
		fontSize: '13px',
		fontWeight: 600,
	},
	saveBtnDisabled: {
		opacity: 0.5,
		cursor: 'not-allowed',
	},
};

export default function APIKeySetup() {
	const { hasApiKey, maskedApiKey, setApiKey } = useChatStore();
	const [keyInput, setKeyInput] = useState('');
	const [showKey, setShowKey] = useState(false);

	if (hasApiKey) {
		return (
			<div style={{ padding: '16px' }}>
				<div style={styles.configured}>
					<svg style={styles.checkIcon} width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
						<path d="M22 11.08V12a10 10 0 11-5.93-9.14" />
						<path d="M22 4L12 14.01l-3-3" />
					</svg>
					<div style={styles.configuredText}>
						<div style={styles.configuredLabel}>API Key Configured</div>
						<div style={styles.maskedKey}>{maskedApiKey}</div>
					</div>
					<button style={styles.removeBtn} onClick={() => setApiKey('')}>
						Remove
					</button>
				</div>
			</div>
		);
	}

	const canSave = keyInput.trim().length > 0;

	return (
		<div style={styles.container}>
			<div style={styles.heroIcon}>
				<svg width="28" height="28" viewBox="0 0 24 24" fill="none" stroke="var(--duradx-primary, #8b5cf6)" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
					<path d="M21 2l-2 2m-7.61 7.61a5.5 5.5 0 11-7.778 7.778 5.5 5.5 0 017.777-7.777zm0 0L15.5 7.5m0 0l3 3L22 7l-3-3m-3.5 3.5L19 4" />
				</svg>
			</div>
			<div style={styles.title}>Connect AI Assistant</div>
			<div style={styles.subtitle}>
				Enter your API key to enable the AI assistant for workflow building help.
			</div>
			<div style={styles.inputWrapper}>
				<input
					style={styles.input}
					type={showKey ? 'text' : 'password'}
					placeholder="sk-..."
					value={keyInput}
					onChange={(e) => setKeyInput(e.target.value)}
					onKeyDown={(e) => {
						if (e.key === 'Enter' && canSave) {
							setApiKey(keyInput.trim());
							setKeyInput('');
						}
					}}
				/>
				<button
					style={styles.toggleBtn}
					onClick={() => setShowKey(!showKey)}
					tabIndex={-1}
				>
					<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
						{showKey ? (
							<>
								<path d="M17.94 17.94A10.07 10.07 0 0112 20c-7 0-11-8-11-8a18.45 18.45 0 015.06-5.94" />
								<path d="M9.9 4.24A9.12 9.12 0 0112 4c7 0 11 8 11 8a18.5 18.5 0 01-2.16 3.19" />
								<line x1="1" y1="1" x2="23" y2="23" />
							</>
						) : (
							<>
								<path d="M1 12s4-8 11-8 11 8 11 8-4 8-11 8-11-8-11-8z" />
								<circle cx="12" cy="12" r="3" />
							</>
						)}
					</svg>
				</button>
			</div>
			<button
				style={{ ...styles.saveBtn, ...(canSave ? {} : styles.saveBtnDisabled) }}
				disabled={!canSave}
				onClick={() => {
					setApiKey(keyInput.trim());
					setKeyInput('');
				}}
			>
				Save Key
			</button>
		</div>
	);
}
