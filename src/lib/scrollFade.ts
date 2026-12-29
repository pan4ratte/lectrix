// A scroller whose content fades out at its top and bottom while there is more past them (the
// start screen's grid of recent files): this keeps how deep each fade is, and the scroller's
// own styles draw it.

import type { Attachment } from 'svelte/attachments';

/** The deepest a fade gets, CSS pixels. */
export const FADE = 40;

/** How deep the fades at the top and the bottom are: as far as there is content hidden past
 * that end, up to `FADE`, so a fade grows as the scrolling starts and is gone at the end. */
export function fadeDepths(scrollTop: number, scrollHeight: number, clientHeight: number): { top: number; bottom: number } {
	const depth = (hidden: number) => Math.min(FADE, Math.max(0, Math.round(hidden)));
	return { top: depth(scrollTop), bottom: depth(scrollHeight - clientHeight - scrollTop) };
}

/** `{@attach scrollFade}`: sets `--fade-top` and `--fade-bottom` on the element as it scrolls
 * and as it or its content changes size. */
export const scrollFade: Attachment<HTMLElement> = (element) => {
	const update = () => {
		const { top, bottom } = fadeDepths(element.scrollTop, element.scrollHeight, element.clientHeight);
		element.style.setProperty('--fade-top', `${top}px`);
		element.style.setProperty('--fade-bottom', `${bottom}px`);
	};
	const sizes = new ResizeObserver(update);
	const watch = () => {
		sizes.disconnect();
		sizes.observe(element);
		for (const child of element.children) sizes.observe(child);
		update();
	};
	const children = new MutationObserver(watch);
	children.observe(element, { childList: true });
	element.addEventListener('scroll', update, { passive: true });
	watch();
	return () => {
		sizes.disconnect();
		children.disconnect();
		element.removeEventListener('scroll', update);
	};
};
