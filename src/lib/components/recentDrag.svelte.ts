// Dragging a recent file of the start screen onto a tool's card, which then works on that
// file instead of asking for one (section 6.1). Pointer events, not HTML drag and drop,
// which the webview keeps for files dropped from Explorer.

import type { RecentFile } from '#lib/ipc/index.ts';

interface RecentDrag {
	file: RecentFile;
	startX: number;
	startY: number;
	x: number;
	y: number;
	/** Past the threshold: a drag, not a click. */
	moving: boolean;
	/** The tool (`data-tool`) under the pointer. */
	tool: string | null;
}

/** What a drop gives: the file, the tool it was dropped on, and where. */
type OnDrop = (file: RecentFile, tool: string, x: number, y: number) => void;

/** Pointer travel before a press on a file becomes a drag. */
const DRAG_THRESHOLD = 6;
/** How near the start screen's top or bottom edge a drag scrolls it, and how fast at most
 * (px, px a frame). */
const SCROLL_EDGE = 40;
const SCROLL_STEP = 16;

export const recentDrag: { current: RecentDrag | null } = $state({ current: null });

let onDrop: OnDrop | null = null;
let scroller: HTMLElement | null = null;
let frame = 0;
/** The pointer has been above the bottom edge: only then does that edge scroll, so that a
 * drag of a file beside it does not run away from the tools, which are above. */
let leftBottom = false;

/** A press on a recent file: a drag starts once the pointer has moved far enough. (A finger
 * scrolls the list.) */
export function startRecentDrag(file: RecentFile, event: PointerEvent, drop: OnDrop) {
	if (event.button !== 0 || event.pointerType === 'touch') return;
	endRecentDrag();
	const { clientX: x, clientY: y } = event;
	recentDrag.current = { file, startX: x, startY: y, x, y, moving: false, tool: null };
	onDrop = drop;
	scroller = (event.currentTarget as HTMLElement).closest<HTMLElement>('.start-screen');
	leftBottom = false;
	window.addEventListener('pointermove', onMove, true);
	window.addEventListener('pointerup', onUp, true);
	window.addEventListener('pointercancel', endRecentDrag, true);
	window.addEventListener('keydown', onKey, true);
	window.addEventListener('blur', endRecentDrag);
}

function onMove(event: PointerEvent) {
	const drag = recentDrag.current;
	if (!drag) return;
	drag.x = event.clientX;
	drag.y = event.clientY;
	if (!drag.moving) {
		if (Math.hypot(drag.x - drag.startX, drag.y - drag.startY) < DRAG_THRESHOLD) return;
		drag.moving = true;
		swallowClick();
		frame = requestAnimationFrame(scrollStep);
	}
	drag.tool = toolAt(drag.x, drag.y);
}

function onUp() {
	const drag = recentDrag.current;
	const drop = onDrop;
	endRecentDrag();
	if (drag?.moving && drag.tool !== null) drop?.(drag.file, drag.tool, drag.x, drag.y);
}

function onKey(event: KeyboardEvent) {
	if (event.key !== 'Escape' || !recentDrag.current?.moving) return;
	event.preventDefault();
	event.stopPropagation();
	endRecentDrag();
}

/** Ends a press or a drag; nothing is dropped. */
export function endRecentDrag() {
	recentDrag.current = null;
	onDrop = null;
	scroller = null;
	cancelAnimationFrame(frame);
	window.removeEventListener('pointermove', onMove, true);
	window.removeEventListener('pointerup', onUp, true);
	window.removeEventListener('pointercancel', endRecentDrag, true);
	window.removeEventListener('keydown', onKey, true);
	window.removeEventListener('blur', endRecentDrag);
}

const toolAt = (x: number, y: number) =>
	document.elementFromPoint(x, y)?.closest<HTMLElement>('[data-tool]')?.dataset.tool ?? null;

/** The button released over the file the drag started on (given up with Esc, too) is a click
 * on it for the browser, which would open the file. The next press ends the wait for it. */
function swallowClick() {
	const stop = new AbortController();
	const options = { capture: true, signal: stop.signal };
	window.addEventListener('pointerdown', () => stop.abort(), options);
	window.addEventListener(
		'click',
		(event) => {
			// Enter and Space press a button as a click without one of the pointer's.
			if (event.detail === 0) return;
			event.preventDefault();
			event.stopPropagation();
			stop.abort();
		},
		options
	);
}

/** Scrolls the start screen while a file is dragged near its top or bottom edge: under the
 * tools, a long list is dragged from with the tools out of sight. */
function scrollStep() {
	const drag = recentDrag.current;
	if (!drag?.moving || !scroller) return;
	const { top, bottom } = scroller.getBoundingClientRect();
	const above = top + SCROLL_EDGE - drag.y;
	const below = drag.y - (bottom - SCROLL_EDGE);
	if (below <= 0) leftBottom = true;
	const step = above > 0 ? -Math.min(SCROLL_STEP, above) : below > 0 && leftBottom ? Math.min(SCROLL_STEP, below) : 0;
	if (step !== 0) {
		scroller.scrollTop += step;
		drag.tool = toolAt(drag.x, drag.y);
	}
	frame = requestAnimationFrame(scrollStep);
}
