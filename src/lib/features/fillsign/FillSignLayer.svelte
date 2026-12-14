<script lang="ts">
	// Fill & Sign (section 6.15): one page's items, as boxes over their drawing in the page's
	// turned layer, in page points scaled to CSS pixels. A tool's click puts its item there (a
	// line or an oval can be dragged out; text is typed in place, and a field found on the
	// page takes it on its line or in its boxes; a mark goes in a found box); the signature
	// and initials follow the pointer until placed. A click on an item picks it (Ctrl or
	// Shift adds it), a drag moves the items picked, a picked item's handles resize it, a
	// double-click on text types in it, and a drag beside the items with Select frames those
	// to pick. The page's own form fields stay above the pages' clicks, to be filled in.
	import { untrack } from 'svelte';

	import { unturnPoint } from '#lib/features/annotations/geometry.ts';
	import type { Rotation } from '#lib/features/viewer/layout.ts';
	import type { FillSignItem } from '#lib/ipc/index.ts';
	import type { DocTab } from '#lib/stores/doc.svelte.ts';

	import {
		ASCENT,
		DEFAULTS,
		MIN_DRAG,
		clampBox,
		clickText,
		itemKey,
		kindLabel,
		markBox,
		scaledBox,
		shapeBox,
		snapAt,
		todayText,
		type Box,
		type FillTool
	} from './fillsign.ts';
	import InkPreview from './InkPreview.svelte';
	import { aspectOf, signatures } from './signatures.svelte.ts';
	import type { FillSignState } from './state.svelte.ts';

	interface Props {
		tab: DocTab;
		fill: FillSignState;
		index: number;
		/** CSS pixels per page point. */
		k: number;
		rotation: Rotation;
		width: number;
		height: number;
	}

	let { tab, fill, index, k, rotation, width, height }: Props = $props();

	const items = $derived(fill.onPage(index));
	const placing = $derived(fill.tool !== 'select');
	const signing = $derived(fill.tool === 'signature' || fill.tool === 'initials');
	const ink = $derived(signing ? signatures.of(fill.tool as 'signature' | 'initials') : null);
	/** The one item picked, on this page: it has handles. */
	const alone = $derived(fill.selection.length === 1 && fill.selection[0]!.page === index ? fill.selection[0]! : null);
	const editing = $derived(fill.editing?.page === index ? fill.editing : null);

	/** How far the pointer goes before a press on an item becomes a move, in CSS pixels. */
	const MOVE_SLOP = 3;
	const MIN_SIZE = 4;

	type Handle = 'nw' | 'n' | 'ne' | 'e' | 'se' | 's' | 'sw' | 'w';
	const CORNERS: readonly Handle[] = ['nw', 'ne', 'se', 'sw'];
	const ALL: readonly Handle[] = ['nw', 'n', 'ne', 'e', 'se', 's', 'sw', 'w'];

	function handlesOf(item: FillSignItem): readonly Handle[] {
		if (item.kind === 'line') return ['w', 'e'];
		if (item.kind === 'oval') return ALL;
		return CORNERS;
	}

	type Gesture =
		| { kind: 'place'; start: [number, number]; at: [number, number] }
		| { kind: 'marquee'; start: [number, number]; box: Box | null; add: boolean; before: string[] }
		| { kind: 'move'; start: [number, number]; client: [number, number]; moved: boolean; item: FillSignItem; from: { item: FillSignItem; box: Box }[] }
		| { kind: 'resize'; item: FillSignItem; box: Box; handle: Handle; start: [number, number] };

	let gesture = $state<Gesture | null>(null);
	/** The last click on an item, for a double-click. */
	let lastClick: { key: string; at: number } | null = null;
	const DOUBLE_CLICK_MS = 500;
	let dragged = $state.raw<Map<string, Box> | null>(null);
	/** Where the pointer is on the page while a signature is placed. */
	let hover = $state<[number, number] | null>(null);
	let layer: HTMLDivElement | undefined = $state();

	function pointAt(event: PointerEvent | MouseEvent): [number, number] {
		const page = layer?.closest('.page');
		if (!page) return [0, 0];
		const r = page.getBoundingClientRect();
		const [x, y] = unturnPoint((event.clientX - r.left) / k, (event.clientY - r.top) / k, rotation, width, height);
		return [Math.min(width, Math.max(0, x)), Math.min(height, Math.max(0, y))];
	}

	function boxOf(item: FillSignItem): Box {
		return dragged?.get(itemKey(item)) ?? fill.boxOf(item);
	}

	function begin(event: PointerEvent, g: Gesture) {
		event.preventDefault();
		event.stopPropagation();
		layer?.setPointerCapture(event.pointerId);
		gesture = g;
	}

	/** The text being typed is written before anything else happens on the pages. */
	function finishTyping() {
		if (fill.editing) void fill.commitText();
	}

	function onLayerDown(event: PointerEvent) {
		if (event.button !== 0) return;
		finishTyping();
		const start = pointAt(event);
		if (placing) {
			if (fill.refuse()) return;
			// Where text and marks would snap: looked for while the press lasts.
			void fill.fieldsOn(index);
			begin(event, { kind: 'place', start, at: start });
			return;
		}
		tab.viewer?.focus();
		const add = event.ctrlKey || event.shiftKey || event.metaKey;
		begin(event, { kind: 'marquee', start, box: null, add, before: fill.selected });
		if (!add) fill.select([]);
	}

	function onItemDown(event: PointerEvent, item: FillSignItem) {
		if (event.button !== 0) return;
		if (fill.editing?.key === itemKey(item)) return;
		finishTyping();
		const add = event.ctrlKey || event.shiftKey || event.metaKey;
		fill.pick(item, add);
		event.preventDefault();
		event.stopPropagation();
		tab.viewer?.focus();
		if (!fill.isSelected(item) || !fill.editable) return;
		const from = fill.selection.filter((s) => s.page === index).map((s) => ({ item: s, box: fill.boxOf(s) }));
		begin(event, { kind: 'move', start: pointAt(event), client: [event.clientX, event.clientY], moved: false, item, from });
	}

	function onHandleDown(event: PointerEvent, item: FillSignItem, handle: Handle) {
		if (event.button !== 0 || !fill.editable) return;
		begin(event, { kind: 'resize', item, box: fill.boxOf(item), handle, start: pointAt(event) });
	}

	function onMove(event: PointerEvent) {
		const [x, y] = pointAt(event);
		if (signing && !gesture) hover = [x, y];
		const g = gesture;
		if (!g) return;
		switch (g.kind) {
			case 'place':
				gesture = { ...g, at: [x, y] };
				break;
			case 'marquee': {
				const [x0, y0] = g.start;
				const box: Box = [Math.min(x0, x), Math.min(y0, y), Math.max(x0, x), Math.max(y0, y)];
				gesture = { ...g, box };
				const hit = items.filter((i) => intersects(fill.boxOf(i), box)).map(itemKey);
				fill.select(g.add ? [...g.before, ...hit] : hit);
				break;
			}
			case 'move': {
				if (!g.moved && Math.hypot(event.clientX - g.client[0], event.clientY - g.client[1]) < MOVE_SLOP) return;
				g.moved = true;
				let dx = x - g.start[0];
				let dy = y - g.start[1];
				if (event.shiftKey) {
					if (Math.abs(dx) > Math.abs(dy)) dy = 0;
					else dx = 0;
				}
				dragged = new Map(g.from.map(({ item, box }) => [itemKey(item), clampBox([box[0] + dx, box[1] + dy, box[2] + dx, box[3] + dy], width, height)]));
				break;
			}
			case 'resize':
				dragged = new Map([[itemKey(g.item), resized(g.item, g.box, g.handle, x, y, x - g.start[0], y - g.start[1])]]);
				break;
		}
	}

	function onUp(event: PointerEvent) {
		const g = gesture;
		if (!g) return;
		gesture = null;
		layer?.releasePointerCapture(event.pointerId);
		switch (g.kind) {
			case 'place':
				void place(fill.tool, g.start, g.at);
				break;
			case 'marquee':
				break;
			case 'move':
			case 'resize': {
				if (g.kind === 'move' && !g.moved) {
					dragged = null;
					// A click on text with the Text tool types in it, as a double-click does with any
					// tool. (The layer has the pointer, so the clicks are counted here.)
					const key = itemKey(g.item);
					const now = performance.now();
					const second = lastClick?.key === key && now - lastClick.at < DOUBLE_CLICK_MS;
					lastClick = second ? null : { key, at: now };
					if (g.item.kind === 'text' && (second || fill.tool === 'text')) fill.editText(g.item);
					return;
				}
				const boxes = dragged;
				dragged = null;
				if (!boxes) return;
				const rects = [...boxes].flatMap(([key, box]) => {
					const item = fill.byKey.get(key);
					return item ? [{ item, box }] : [];
				});
				void fill.setRects(rects, g.kind === 'resize');
				break;
			}
		}
	}

	function onCancel() {
		gesture = null;
		dragged = null;
	}

	function onLeave() {
		hover = null;
	}

	function onKey(event: KeyboardEvent) {
		if (event.key === 'Escape' && gesture) {
			event.preventDefault();
			event.stopPropagation();
			if (gesture.kind === 'marquee') fill.select(gesture.before);
			onCancel();
		}
	}

	function intersects(a: Box, b: Box): boolean {
		return a[0] < b[2] && a[2] > b[0] && a[1] < b[3] && a[3] > b[1];
	}

	/** `b` with handle `h` dragged to (x, y), or by (dx, dy): text, marks and signatures keep
	 * their shape; a line only gets longer or shorter. */
	function resized(item: FillSignItem, b: Box, h: Handle, x: number, y: number, dx: number, dy: number): Box {
		if (item.kind !== 'line' && item.kind !== 'oval' && (h === 'nw' || h === 'ne' || h === 'se' || h === 'sw')) {
			const s = scaledBox(b, h, x, y, MIN_SIZE);
			return s[0] < 0 || s[1] < 0 || s[2] > width || s[3] > height ? b : s;
		}
		let [x0, y0, x1, y1] = b;
		if (h.includes('w')) x0 = Math.max(0, Math.min(x1 - MIN_SIZE, x0 + dx));
		if (h.includes('e')) x1 = Math.min(width, Math.max(x0 + MIN_SIZE, x1 + dx));
		if (h.includes('n')) y0 = Math.max(0, Math.min(y1 - MIN_SIZE, y0 + dy));
		if (h.includes('s')) y1 = Math.min(height, Math.max(y0 + MIN_SIZE, y1 + dy));
		return [x0, y0, x1, y1];
	}

	function handleAt(b: Box, h: Handle): [number, number] {
		const x = h.includes('w') ? b[0] : h.includes('e') ? b[2] : (b[0] + b[2]) / 2;
		const y = h.includes('n') ? b[1] : h.includes('s') ? b[3] : (b[1] + b[3]) / 2;
		return [x, y];
	}

	function handleCursor(h: Handle): string {
		const order: Handle[] = ['n', 'ne', 'e', 'se', 's', 'sw', 'w', 'nw'];
		const turned = order[(order.indexOf(h) + rotation / 45) % 8]!;
		return turned === 'n' || turned === 's'
			? 'ns-resize'
			: turned === 'e' || turned === 'w'
				? 'ew-resize'
				: turned === 'ne' || turned === 'sw'
					? 'nesw-resize'
					: 'nwse-resize';
	}

	/** A tool's item, put where it was pressed (`start`) and let go (`end`). */
	async function place(tool: FillTool, start: [number, number], end: [number, number]) {
		if (tool === 'select' || fill.refuse()) return;
		const [x, y] = start;
		const color = fill.color;
		const size = fill.sizeFor(tool);
		const base = { page: index, color, charSpacing: 0, detected: false, ink: null, text: '' };
		if (tool === 'line' || tool === 'oval') {
			const box = clampBox(shapeBox(tool, x, y, end[0], end[1], size), width, height);
			await fill.add({ ...base, kind: tool, rect: box, size });
			return;
		}
		if (tool === 'signature' || tool === 'initials') {
			const made = signatures.of(tool);
			if (!made) return;
			const h = tool === 'signature' ? DEFAULTS.signature : DEFAULTS.initials;
			const w = h * aspectOf(made);
			const box = clampBox([x - w / 2, y - h / 2, x + w / 2, y + h / 2], width, height);
			hover = null;
			// One signature a time: the items picked then are what was placed.
			fill.tool = 'select';
			await fill.add({ ...base, kind: 'signature', rect: box, size: h, ink: made }, tool === 'initials');
			return;
		}
		const snap = snapAt(await fill.fieldsOn(index), x, y, tool, size);
		if (tool === 'text' || tool === 'date') {
			if (snap?.kind === 'mark' && tool === 'text') {
				await fill.add({ ...base, kind: 'check', rect: snap.box, size: snap.side, detected: true });
				return;
			}
			const at = snap?.kind === 'text' ? snap : { ...clickText(x, y, size), size, charSpacing: 0 };
			const detected = snap?.kind === 'text';
			if (tool === 'date') {
				await fill.add({ ...base, kind: 'text', rect: [at.x, at.y, at.x, at.y], size: at.size, charSpacing: at.charSpacing, detected, text: todayText() });
				return;
			}
			fill.type({ key: null, page: index, x: at.x, y: at.y, size: at.size, charSpacing: at.charSpacing, detected, text: '' });
			return;
		}
		// A check mark, a cross or a dot: in the box found there, or centred on the click.
		const box = snap?.kind === 'mark' ? snap.box : clampBox(markBox(x, y, size), width, height);
		await fill.add({ ...base, kind: tool, rect: box, size: snap?.kind === 'mark' ? snap.side : size, detected: snap?.kind === 'mark' });
	}

	// ----- the text being typed -----

	/** CSS fonts that stand in for Helvetica and Courier, which Rust writes the text in. */
	const SANS = 'Helvetica, Arial, "Liberation Sans", "Nimbus Sans", sans-serif';
	const MONO = '"Courier New", Courier, "Liberation Mono", "Nimbus Mono PS", monospace';
	/** Where a line's baseline lies under its top, in sizes, in those fonts at line-height 1. */
	const CSS_BASELINE_SANS = 0.847;
	const CSS_BASELINE_MONO = 0.767;

	const measure = (() => {
		let ctx: CanvasRenderingContext2D | null = null;
		return (text: string, font: string) => {
			ctx ??= document.createElement('canvas').getContext('2d');
			if (!ctx) return text.length * 50;
			ctx.font = font;
			return ctx.measureText(text).width;
		};
	})();

	/** The editor's size in page points: its widest line (and room for the caret), and its
	 * lines. */
	const editorSize = $derived.by(() => {
		if (!editing) return { w: 0, h: 0 };
		const comb = editing.charSpacing > 0;
		const lines = editing.text.split('\n');
		const font = `100px ${comb ? MONO : SANS}`;
		const widest = Math.max(...lines.map((l) => (measure(l, font) / 100) * editing.size + l.length * editing.charSpacing));
		return { w: widest + editing.size * 1.2, h: lines.length * editing.size };
	});

	/** The item being typed in: focused once, its text all there to change. */
	function editor(node: HTMLTextAreaElement) {
		node.focus();
		const end = () => node.setSelectionRange(node.value.length, node.value.length);
		end();
		// After the double-click that opened it, which would select a word.
		const frame = requestAnimationFrame(end);
		return () => cancelAnimationFrame(frame);
	}

	function onEditorKey(event: KeyboardEvent) {
		if (event.key === 'Escape' || (event.key === 'Enter' && (event.ctrlKey || event.metaKey))) {
			event.preventDefault();
			event.stopPropagation();
			void fill.commitText();
			tab.viewer?.focus();
		}
	}

	// The tool's ghost goes when the tool does.
	$effect(() => {
		if (!signing) untrack(() => (hover = null));
	});
</script>

<svelte:window onkeydowncapture={onKey} />

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
	bind:this={layer}
	class="absolute inset-0"
	class:cursor-crosshair={placing && !signing && fill.tool !== 'text' && fill.tool !== 'date'}
	class:cursor-text={fill.tool === 'text' || fill.tool === 'date'}
	class:cursor-none={signing && ink !== null}
	data-fill-sign
	data-fill-layer={index}
	onpointerdown={onLayerDown}
	onpointermove={onMove}
	onpointerup={onUp}
	onpointercancel={onCancel}
	onpointerleave={onLeave}
></div>

<!-- Above the page's form fields, which lie between: they are filled in as ever. -->
<div class="pointer-events-none absolute inset-0 z-[2]" data-fill-sign>
	{#each items as item (itemKey(item))}
		{@const b = boxOf(item)}
		{@const picked = fill.isSelected(item)}
		<!-- svelte-ignore a11y_no_static_element_interactions -->
		<div
			class={['fill-item pointer-events-auto', picked && 'fill-item-picked']}
			class:cursor-move={picked && fill.editable}
			class:invisible={editing?.key === itemKey(item)}
			style:left="{b[0] * k}px"
			style:top="{b[1] * k}px"
			style:width="{(b[2] - b[0]) * k}px"
			style:height="{(b[3] - b[1]) * k}px"
			data-fill-item="{index}:{item.id}"
			data-fill-kind={item.kind}
			onpointerdown={(event) => onItemDown(event, item)}
			onpointermove={onMove}
			onpointerup={onUp}
			onpointercancel={onCancel}
			oncontextmenu={() => {
				if (!picked) fill.pick(item, false);
			}}
		>
			<span class="sr-only">{kindLabel(item.kind)}{item.text ? `: ${item.text}` : ''}</span>
		</div>
	{/each}

	{#if alone && fill.editable && !editing}
		{@const b = boxOf(alone)}
		{#each handlesOf(alone) as h (h)}
			{@const at = handleAt(b, h)}
			<!-- svelte-ignore a11y_no_static_element_interactions -->
			<div
				class="design-handle pointer-events-auto"
				style:left="{at[0] * k}px"
				style:top="{at[1] * k}px"
				style:cursor={handleCursor(h)}
				data-fill-handle={h}
				onpointerdown={(event) => onHandleDown(event, alone, h)}
				onpointermove={onMove}
				onpointerup={onUp}
				onpointercancel={onCancel}
			></div>
		{/each}
	{/if}

	{#if gesture?.kind === 'marquee' && gesture.box}
		{@const b = gesture.box}
		<div
			class="design-marquee"
			style:left="{b[0] * k}px"
			style:top="{b[1] * k}px"
			style:width="{(b[2] - b[0]) * k}px"
			style:height="{(b[3] - b[1]) * k}px"
		></div>
	{:else if gesture?.kind === 'place' && (fill.tool === 'line' || fill.tool === 'oval')}
		{@const b = shapeBox(fill.tool, gesture.start[0], gesture.start[1], gesture.at[0], gesture.at[1], fill.sizeFor(fill.tool))}
		{#if Math.abs(gesture.at[0] - gesture.start[0]) >= MIN_DRAG || Math.abs(gesture.at[1] - gesture.start[1]) >= MIN_DRAG}
			<div
				class="design-draft"
				class:rounded-full={fill.tool === 'oval'}
				style:left="{b[0] * k}px"
				style:top="{b[1] * k}px"
				style:width="{(b[2] - b[0]) * k}px"
				style:height="{(b[3] - b[1]) * k}px"
			></div>
		{/if}
	{/if}

	{#if hover && ink && !gesture}
		{@const h = fill.tool === 'signature' ? DEFAULTS.signature : DEFAULTS.initials}
		<div
			class="fill-ghost"
			style:left="{(hover[0] - (h * aspectOf(ink)) / 2) * k}px"
			style:top="{(hover[1] - h / 2) * k}px"
			data-fill-ghost
		>
			<InkPreview {ink} height={h * k} color={fill.color} />
		</div>
	{/if}

	{#if editing}
		{@const comb = editing.charSpacing > 0}
		{@const lead = (ASCENT - (comb ? CSS_BASELINE_MONO : CSS_BASELINE_SANS)) * editing.size}
		<textarea
			class="fill-editor pointer-events-auto"
			style:left="{editing.x * k}px"
			style:top="{(editing.y + lead) * k}px"
			style:width="{editorSize.w * k}px"
			style:height="{editorSize.h * k}px"
			style:font-family={comb ? MONO : SANS}
			style:font-size="{editing.size * k}px"
			style:line-height="{editing.size * k}px"
			style:letter-spacing="{editing.charSpacing * k}px"
			style:color={editing.color}
			aria-label={editing.key ? 'Text' : 'New text'}
			spellcheck="false"
			wrap="off"
			bind:value={editing.text}
			onkeydown={onEditorKey}
			onblur={() => void fill.commitText()}
			onpointerdown={(event) => event.stopPropagation()}
			data-fill-editor
			{@attach editor}
		></textarea>
	{/if}
</div>
