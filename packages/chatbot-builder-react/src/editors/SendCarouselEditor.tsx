import React from 'react';
import type { SendCarouselConfig, CarouselCard } from '../types';

interface Props {
	config: SendCarouselConfig;
	onChange: (config: SendCarouselConfig) => void;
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

const emptyCard = (): CarouselCard => ({ title: '', subtitle: '', imageUrl: '' });

const SendCarouselEditor: React.FC<Props> = ({ config, onChange }) => {
	const cards = config.cards ?? [];

	const updateCard = (idx: number, patch: Partial<CarouselCard>) => {
		const next = cards.map((c, i) => (i === idx ? { ...c, ...patch } : c));
		onChange({ ...config, cards: next });
	};

	const removeCard = (idx: number) => {
		onChange({ ...config, cards: cards.filter((_, i) => i !== idx) });
	};

	const addCard = () => {
		onChange({ ...config, cards: [...cards, emptyCard()] });
	};

	return (
		<div style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
			{cards.map((card, idx) => (
				<div
					key={idx}
					style={{
						padding: 10,
						borderRadius: 8,
						border: '1px solid var(--color-border)',
						display: 'flex',
						flexDirection: 'column',
						gap: 8,
					}}
				>
					<div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
						<span style={{ fontSize: 12, fontWeight: 600 }}>Card {idx + 1}</span>
						<button type="button" style={{ ...btnStyle, color: '#ef4444' }} onClick={() => removeCard(idx)}>
							Remove
						</button>
					</div>
					<input
						type="text"
						style={inputStyle}
						placeholder="Title"
						value={card.title}
						onChange={(e) => updateCard(idx, { title: e.target.value })}
					/>
					<input
						type="text"
						style={inputStyle}
						placeholder="Subtitle"
						value={card.subtitle ?? ''}
						onChange={(e) => updateCard(idx, { subtitle: e.target.value })}
					/>
					<input
						type="text"
						style={inputStyle}
						placeholder="Image URL"
						value={card.imageUrl ?? ''}
						onChange={(e) => updateCard(idx, { imageUrl: e.target.value })}
					/>
				</div>
			))}
			<button type="button" style={btnStyle} onClick={addCard}>
				+ Add Card
			</button>
		</div>
	);
};

export default React.memo(SendCarouselEditor);
