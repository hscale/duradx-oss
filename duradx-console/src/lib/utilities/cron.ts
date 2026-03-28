/**
 * Cron utility - simple next run estimation for DuraDX scheduler
 */

/**
 * Parse a 5-field cron expression and return the next Date after `after`.
 * Returns null if the expression is invalid or next run is beyond 1 year.
 */
export function parseNextRun(cronExpr: string, after: Date = new Date()): Date | null {
	const fields = cronExpr.trim().split(/\s+/);
	if (fields.length !== 5) return null;

	const [minuteField, hourField, domField, monthField, dowField] = fields;

	const maxTries = 525_600; // minutes in a year
	const cur = new Date(after.getTime());
	cur.setSeconds(0, 0);
	cur.setMinutes(cur.getMinutes() + 1); // start from next minute

	for (let i = 0; i < maxTries; i++) {
		if (
			matchField(monthField, cur.getMonth() + 1, 1, 12) &&
			matchField(domField, cur.getDate(), 1, 31) &&
			matchField(dowField, cur.getDay(), 0, 6) &&
			matchField(hourField, cur.getHours(), 0, 23) &&
			matchField(minuteField, cur.getMinutes(), 0, 59)
		) {
			return cur;
		}
		cur.setMinutes(cur.getMinutes() + 1);
	}
	return null;
}

function matchField(field: string, value: number, min: number, max: number): boolean {
	if (field === '*') return true;

	const parts = field.split(',');
	for (const part of parts) {
		if (part.includes('/')) {
			const [range, step] = part.split('/');
			const stepN = parseInt(step, 10);
			if (isNaN(stepN)) return false;
			const start = range === '*' ? min : parseInt(range, 10);
			if (!isNaN(start) && value >= start && (value - start) % stepN === 0) return true;
		} else if (part.includes('-')) {
			const [lo, hi] = part.split('-').map(Number);
			if (value >= lo && value <= hi) return true;
		} else {
			if (parseInt(part, 10) === value) return true;
		}
	}
	return false;
}

/**
 * Format a cron expression into a human-readable string.
 */
export function formatCron(cronExpr: string): string {
	const fields = cronExpr.trim().split(/\s+/);
	if (fields.length !== 5) return cronExpr;
	const [minute, hour, dom, month, dow] = fields;

	if (minute === '*' && hour === '*' && dom === '*' && month === '*' && dow === '*') return 'Every minute';
	if (dom === '*' && month === '*' && dow === '*') {
		if (minute === '0' && hour === '*') return 'Every hour';
		if (minute === '0') return `Daily at ${hour.padStart(2, '0')}:00`;
		if (hour !== '*') return `Daily at ${hour.padStart(2, '0')}:${minute.padStart(2, '0')}`;
	}
	return cronExpr;
}
