<script lang="ts">
	// A small picture of Lectrix's window with the annotation toolbar in one of its places
	// (Settings > Toolbars): the title bar with a tab, the view bar with the page and zoom
	// boxes, a page, and the toolbar as it is there: the colour, a line, then the tools, the
	// first one active. Drawn in the app's own colours, so it follows the theme, with the
	// tools' own icons.
	import { Highlighter, PenLine, StickyNote, Strikethrough, TextCursor, Type, Underline } from '@lucide/svelte';

	import { PRESET_COLORS } from '#lib/features/annotations/tools.ts';

	import type { ToolbarPlace } from './schema.ts';

	let { place }: { place: ToolbarPlace } = $props();

	const W = 160;
	const H = 108;
	/** The title bar's and the view bar's heights, and a side toolbar's width. */
	const TITLE = 12;
	const VIEW = 14;
	const DOCK = 13;
	/** A tool's box, and its icon in it. */
	const BOX = 9;
	const ICON = 6.5;

	const TOOLS = [TextCursor, Highlighter, Underline, Strikethrough, StickyNote, PenLine, Type];
	const YELLOW = PRESET_COLORS[0]?.value;

	const stacked = $derived(place === 'left' || place === 'right');
	/** Along the toolbar: the colour, the line, the tools a step apart. */
	const step = $derived(stacked ? 9 : 10);
	const length = $derived(16 + TOOLS.length * step);
	/** Where the toolbar starts (the colour's near edge) and the middle across it. */
	const start = $derived(place === 'top' ? 63 : place === 'floating' ? (W - length) / 2 : TITLE + VIEW + 3);
	const across = $derived(place === 'top' ? TITLE + VIEW / 2 : place === 'floating' ? H - 14 : place === 'left' ? DOCK / 2 : W - DOCK / 2);
	/** The page and zoom boxes: beside the toolbar, or alone in the middle. */
	const boxes = $derived(place === 'top' ? 17 : 58);
	/** The pages' part of the window, and the page in it. */
	const paneX = $derived(place === 'left' ? DOCK : 0);
	const paneW = $derived(stacked ? W - DOCK : W);
	const pageW = 98;
	const pageX = $derived(paneX + (paneW - pageW) / 2);
	const pageY = TITLE + VIEW + 6;

	/** A point `along` the toolbar, from its start. */
	const at = (along: number) => (stacked ? { x: across, y: start + along } : { x: start + along, y: across });
</script>

<svg viewBox="0 0 {W} {H}" class="toolbar-drawing" aria-hidden="true">
	<rect width={W} height={H} class="drawn-canvas" />
	<rect x={pageX} y={pageY} width={pageW} height={H} class="drawn-page" />
	<g class="drawn-page-text">
		<rect x={pageX + 10} y={pageY + 9} width="46" height="4" rx="1" />
		{#each [78, 72, 76, 40, 78, 70, 74] as width, i (i)}
			<rect x={pageX + 10} y={pageY + 19 + i * 7 + (i > 3 ? 4 : 0)} {width} height="2" rx="1" />
		{/each}
	</g>
	<rect x={pageX + 9} y={pageY + 25} width="42" height="4" fill={YELLOW} class="drawn-highlight" />

	<rect width={W} height={TITLE + VIEW} class="drawn-bar" />
	<line x1="0" x2={W} y1={TITLE + VIEW} y2={TITLE + VIEW} class="drawn-line" />
	<rect x="4" y="4" width="4.5" height="4.5" rx="1.2" class="drawn-accent" />
	<g class="drawn-text">
		{#each [12, 20, 28] as x (x)}<rect {x} y="5.4" width="5.5" height="1.6" rx="0.8" />{/each}
	</g>
	<rect x="39" y="2.4" width="34" height="8" rx="2.4" class="drawn-tab" />
	<g class="drawn-text"><rect x="43" y="5.6" width="20" height="1.6" rx="0.8" /></g>
	<path d="M137 6.4h4M145 4.4h4v4h-4zM153 4.4l4 4m0-4l-4 4" class="drawn-stroke" />

	<path d="M4 {TITLE + 4.5}h6v5.4h-6zM6 {TITLE + 4.5}v5.4M150 {TITLE + 4.5}h6v5.4h-6zM154 {TITLE + 4.5}v5.4" class="drawn-stroke" />
	{#each [0, 22] as x (x)}
		<rect x={boxes + x} y={TITLE + 3} width="18" height="8" rx="2" class="drawn-field" />
		<g class="drawn-text"><rect x={boxes + x + 4} y={TITLE + 6.2} width="8" height="1.6" rx="0.8" /></g>
	{/each}

	{#if stacked}
		<rect x={place === 'left' ? 0 : W - DOCK} y={TITLE + VIEW + 0.4} width={DOCK} height={H} class="drawn-bar" />
		<line
			x1={place === 'left' ? DOCK : W - DOCK}
			x2={place === 'left' ? DOCK : W - DOCK}
			y1={TITLE + VIEW}
			y2={H}
			class="drawn-line"
		/>
	{:else if place === 'floating'}
		<rect x={start - 3} y={across - 7} width={length + 5} height="14" rx="3" class="drawn-floating" />
	{/if}
	<circle cx={at(4).x} cy={at(4).y} r="3" fill={YELLOW} class="drawn-colour" />
	<line
		x1={stacked ? across - 3.5 : at(10.5).x}
		x2={stacked ? across + 3.5 : at(10.5).x}
		y1={stacked ? at(10.5).y : across - 3.5}
		y2={stacked ? at(10.5).y : across + 3.5}
		class="drawn-line"
	/>
	{#each TOOLS as Tool, i (i)}
		{@const middle = at(18 + i * step)}
		{#if i === 0}
			<rect x={middle.x - BOX / 2} y={middle.y - BOX / 2} width={BOX} height={BOX} rx="2" class="drawn-active" />
		{/if}
		<Tool x={middle.x - ICON / 2} y={middle.y - ICON / 2} size={ICON} strokeWidth={2.6} class={i === 0 ? 'drawn-tool-active' : 'drawn-tool'} />
	{/each}
</svg>
