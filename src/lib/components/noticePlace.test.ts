import { expect, it } from 'vitest';

import { noticePlace } from './noticePlace.svelte.ts';

const window = { width: 1300, height: 800 };
/** Pages between a left pane and a right pane of 260 px. */
const pages = { left: 230, top: 120, right: 1040, bottom: 800 };

it('puts notifications in the corner of the pages, not over the side pane', () => {
	expect(noticePlace(pages, null, window)).toEqual({ right: 276, bottom: 16, width: 384 });
	expect(noticePlace(null, null, window)).toEqual({ right: 16, bottom: 16, width: 384 });
});

it('keeps them clear of the floating toolbar only where it is in the way', () => {
	const bar = (left: number, right: number) => ({ edge: 'bottom' as const, box: { left, top: 742, right, bottom: 786 } });
	expect(noticePlace(pages, bar(455, 815), window).bottom).toBe(74);
	expect(noticePlace(pages, bar(300, 640), window).bottom).toBe(16);
	const side = { edge: 'right' as const, box: { left: 970, top: 200, right: 1014, bottom: 600 } };
	expect(noticePlace(pages, side, window)).toEqual({ right: 346, bottom: 16, width: 384 });
});

it('makes them narrower in narrow pages, down to a width that can be read', () => {
	expect(noticePlace({ ...pages, left: 700 }, null, window).width).toBe(308);
	expect(noticePlace({ ...pages, left: 1000 }, null, window).width).toBe(240);
});
