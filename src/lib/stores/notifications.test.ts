import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { lifetime, Notifications, type NewToast } from './notifications.svelte.ts';

const button = { label: 'Undo', run: () => {} };
const done = (message: string, more: Partial<NewToast> = {}): NewToast => ({ kind: 'done', message, ...more });
const stuck = (message: string): NewToast => ({ kind: 'error', message, actions: [button] });
const shown = (n: Notifications) => n.shown.map((t) => t.message);

beforeEach(() => void vi.useFakeTimers());
afterEach(() => void vi.useRealTimers());

describe('how long a notification stays', () => {
	it('is long enough to read it, and longer with a button', () => {
		expect(lifetime(done('Copied.'))).toBe(5000);
		expect(lifetime(done('One two three four.', { suggestion: Array(26).fill('word').join(' ') }))).toBe(15_000);
		expect(lifetime(done('Copied.', { actions: [button] }))).toBe(15_000);
		expect(lifetime({ kind: 'error', message: 'It failed.' })).toBe(12_000);
	});

	it('is until it is closed for an error with a way out, and for news of the app', () => {
		expect(lifetime(stuck('It failed.'))).toBeNull();
		expect(lifetime({ kind: 'info', message: 'Updated.', news: true })).toBeNull();
	});

	it('does not run while they are held, and then goes on', () => {
		const n = new Notifications();
		n.add(done('Copied.'));
		vi.advanceTimersByTime(1000);
		n.hold(true);
		vi.advanceTimersByTime(60_000);
		expect(shown(n)).toEqual(['Copied.']);
		n.hold(false);
		vi.advanceTimersByTime(3900);
		expect(shown(n)).toEqual(['Copied.']);
		vi.advanceTimersByTime(200);
		expect(shown(n)).toEqual([]);
	});

	it('leaves a moment after they are let go of, however little was left', () => {
		const n = new Notifications();
		n.add(done('Copied.'));
		vi.advanceTimersByTime(4900);
		n.hold(true);
		n.hold(false);
		vi.advanceTimersByTime(1900);
		expect(shown(n)).toEqual(['Copied.']);
	});
});

describe('several notifications', () => {
	it('a repeat takes the place of the one before, and starts its time again', () => {
		const n = new Notifications();
		n.add(done('Copied page 1.', { topic: 'copied' }));
		n.add(done('Saved.'));
		const id = n.shown[0]!.id;
		vi.advanceTimersByTime(4000);
		n.add(done('Copied page 2.', { topic: 'copied' }));
		expect(shown(n)).toEqual(['Copied page 2.', 'Saved.']);
		expect(n.shown[0]!.id).toBe(id);
		vi.advanceTimersByTime(4000);
		expect(shown(n)).toEqual(['Copied page 2.']);
		n.add(done('Copied page 2.', { topic: 'copied' }));
		expect(n.shown).toHaveLength(1);
	});

	it('a fourth sends away the oldest that would go by itself, not an error', () => {
		const n = new Notifications();
		n.add({ kind: 'error', message: 'e' });
		for (const m of ['a', 'b', 'c']) n.add(done(m));
		expect(shown(n)).toEqual(['e', 'b', 'c']);
	});

	it('those that stay until closed wait for room, and come back', () => {
		const n = new Notifications();
		for (const m of ['1', '2', '3', '4']) n.add(stuck(m));
		expect(shown(n)).toEqual(['2', '3', '4']);
		n.dismiss(n.shown[2]!.id);
		expect(shown(n)).toEqual(['1', '2', '3']);
	});

	it('one that waits is not gone by the time there is room', () => {
		const n = new Notifications();
		n.add({ kind: 'error', message: 'waits' });
		for (const m of ['1', '2', '3']) n.add(stuck(m));
		vi.advanceTimersByTime(60_000);
		n.dismiss(n.shown[0]!.id);
		expect(shown(n)).toEqual(['waits', '2', '3']);
		vi.advanceTimersByTime(12_100);
		expect(shown(n)).toEqual(['2', '3']);
		n.clear();
		expect(shown(n)).toEqual([]);
	});
});
