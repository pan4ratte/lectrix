// The arrow keys of a radio group (Segmented.svelte, the toolbar's places in Settings): they
// move to another option and choose it, going round at the ends; Home and End go to them.

/** The option a key goes to from the one at `index` of `count`, or null for another key. */
export function radioStep(key: string, index: number, count: number): number | null {
	const last = count - 1;
	switch (key) {
		case 'ArrowRight':
		case 'ArrowDown':
			return index === last ? 0 : index + 1;
		case 'ArrowLeft':
		case 'ArrowUp':
			return index === 0 ? last : index - 1;
		case 'Home':
			return 0;
		case 'End':
			return last;
		default:
			return null;
	}
}
