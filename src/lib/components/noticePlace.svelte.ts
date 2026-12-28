// Where notifications go (docs/spec/notifications.md): in the lower right corner of the pages, not
// of the window, so that they are never over the side pane; above the floating annotation
// toolbar where it is in their way, and beside it where it is at the right.

/** The space between a notification and the edges it is at. */
export const NOTICE_GAP = 16;
/** How wide a notification is at most, and the least it is made to fit narrow pages. */
export const NOTICE_WIDTH = 384;
export const NOTICE_MIN_WIDTH = 240;

/** A box in the window, in pixels from its upper left corner. */
export interface Box {
	left: number;
	top: number;
	right: number;
	bottom: number;
}

export interface NoticePlace {
	/** From the window's right and bottom edges. */
	right: number;
	bottom: number;
	width: number;
}

/** The place of notifications in `area` (the pages; the window without any), clear of the
 * floating `toolbar` at the bottom or the right of it. */
export function noticePlace(
	area: Box | null,
	toolbar: { box: Box; edge: 'bottom' | 'right' } | null,
	window: { width: number; height: number }
): NoticePlace {
	const within = area ?? { left: 0, top: 0, right: window.width, bottom: window.height };
	const edge = toolbar?.edge === 'right' ? toolbar.box.left : within.right;
	const width = Math.min(NOTICE_WIDTH, Math.max(NOTICE_MIN_WIDTH, edge - within.left - 2 * NOTICE_GAP));
	const under = toolbar?.edge === 'bottom' && toolbar.box.right > edge - NOTICE_GAP - width ? toolbar.box.top : within.bottom;
	return { right: window.width - edge + NOTICE_GAP, bottom: window.height - under + NOTICE_GAP, width };
}

const areas: HTMLElement[] = [];
let toolbar: { node: HTMLElement; edge: 'bottom' | 'right' } | null = null;
let observer: ResizeObserver | null = null;

class Place {
	current = $state<NoticePlace>({ right: NOTICE_GAP, bottom: NOTICE_GAP, width: NOTICE_WIDTH });

	measure = () => {
		// (Pages that are going, as another tab is shown, have no size any more.)
		const area = areas.findLast((node) => node.isConnected && node.offsetWidth > 0)?.getBoundingClientRect() ?? null;
		const next = noticePlace(area, barBox(), { width: innerWidth, height: innerHeight });
		const now = this.current;
		if (next.right !== now.right || next.bottom !== now.bottom || next.width !== now.width) this.current = next;
	};
}

export const place = new Place();

/** The toolbar's box where it rests: it moves as it hides. (Its transform centres it along
 * its edge, which its offsets don't say.) */
function barBox() {
	const parent = toolbar?.node.offsetParent?.getBoundingClientRect();
	if (!toolbar || !parent) return null;
	const { node, edge } = toolbar;
	const left = parent.left + node.offsetLeft - (edge === 'bottom' ? node.offsetWidth / 2 : 0);
	const top = parent.top + node.offsetTop - (edge === 'right' ? node.offsetHeight / 2 : 0);
	return { edge, box: { left, top, right: left + node.offsetWidth, bottom: top + node.offsetHeight } };
}

function watch(node: HTMLElement) {
	observer ??= new ResizeObserver(place.measure);
	observer.observe(node);
	return () => {
		observer?.unobserve(node);
		place.measure();
	};
}

/** The pages (or what is in their place): notifications go in their corner. */
export function noticeArea(node: HTMLElement) {
	areas.push(node);
	const stop = watch(node);
	return () => {
		areas.splice(areas.indexOf(node), 1);
		stop();
	};
}

/** The annotation toolbar, floating at `edge`: notifications keep clear of it. */
export const noticeToolbar = (edge: string | null) => (node: HTMLElement) => {
	if (edge !== 'bottom' && edge !== 'right') return;
	const own = { node, edge } as const;
	toolbar = own;
	const stop = watch(node);
	return () => {
		if (toolbar === own) toolbar = null;
		stop();
	};
};
