import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import type { MergeProgress } from '#lib/ipc/index.ts';

import { FilesReading, SHOWN_AFTER } from './reading.svelte.ts';

const read = (done: number, part = 0): MergeProgress => ({ stage: 'reading', done, total: 3, part });

describe('reading files', () => {
	beforeEach(() => vi.useFakeTimers());
	afterEach(() => vi.useRealTimers());

	it('shows how far only once it takes a moment', () => {
		const reading = new FilesReading(() => {});
		reading.report(read(0));
		reading.report(read(1));
		vi.advanceTimersByTime(SHOWN_AFTER - 1);
		expect(reading.progress).toBeNull();
		vi.advanceTimersByTime(1);
		expect(reading.progress).toEqual(read(1));
		reading.report(read(3));
		// Out of order, from another thread.
		reading.report(read(2));
		expect(reading.progress).toEqual(read(3));
		expect(reading.end()).toBe(false);
		expect(reading.progress).toBeNull();
	});

	it('goes on within a file', () => {
		const reading = new FilesReading(() => {});
		reading.report(read(1, 0.25));
		vi.advanceTimersByTime(SHOWN_AFTER);
		reading.report(read(1, 0.5));
		reading.report(read(1, 0.4));
		expect(reading.progress).toEqual(read(1, 0.5));
	});

	it('shows nothing for files read at once', () => {
		const reading = new FilesReading(() => {});
		reading.report(read(3));
		reading.end();
		vi.advanceTimersByTime(SHOWN_AFTER * 2);
		expect(reading.progress).toBeNull();
	});

	it('is stopped once, and starts afresh', () => {
		const cancel = vi.fn();
		const reading = new FilesReading(cancel);
		reading.report(read(2));
		reading.stop();
		reading.stop();
		expect(cancel).toHaveBeenCalledOnce();
		expect(reading.end()).toBe(true);
		reading.report(read(0));
		vi.advanceTimersByTime(SHOWN_AFTER);
		expect(reading.progress).toEqual(read(0));
		expect(reading.stopping).toBe(false);
		expect(reading.end()).toBe(false);
	});
});
