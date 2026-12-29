import { describe, expect, it } from 'vitest';

import { radioStep } from './radio.ts';

describe('the arrow keys of a radio group', () => {
	it('go round at the ends, and leave other keys alone', () => {
		expect(radioStep('ArrowRight', 0, 4)).toBe(1);
		expect(radioStep('ArrowDown', 3, 4)).toBe(0);
		expect(radioStep('ArrowLeft', 0, 4)).toBe(3);
		expect(radioStep('ArrowUp', 2, 4)).toBe(1);
		expect(radioStep('Home', 2, 4)).toBe(0);
		expect(radioStep('End', 0, 4)).toBe(3);
		expect(radioStep('Tab', 0, 4)).toBeNull();
	});
});
