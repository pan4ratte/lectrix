import { describe, expect, it } from 'vitest';

import { FADE, fadeDepths } from './scrollFade.ts';

describe('fadeDepths', () => {
	it('has no fade when everything shows', () => {
		expect(fadeDepths(0, 300, 300)).toEqual({ top: 0, bottom: 0 });
	});
	it('fades only the end with more past it', () => {
		expect(fadeDepths(0, 1000, 300)).toEqual({ top: 0, bottom: FADE });
		expect(fadeDepths(700, 1000, 300)).toEqual({ top: FADE, bottom: 0 });
		expect(fadeDepths(350, 1000, 300)).toEqual({ top: FADE, bottom: FADE });
	});
	it('grows with the scrolling', () => {
		expect(fadeDepths(10, 1000, 300).top).toBe(10);
		expect(fadeDepths(690, 1000, 300).bottom).toBe(10);
	});
	it('stays at nothing past the ends', () => {
		expect(fadeDepths(-20, 300, 300)).toEqual({ top: 0, bottom: 20 });
		expect(fadeDepths(720, 1000, 300).bottom).toBe(0);
	});
});
