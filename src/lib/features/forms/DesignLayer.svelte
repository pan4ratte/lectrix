<script lang="ts">
	// Prepare form (section 6.15): the fields of one page as boxes with their names, in the
	// page's turned layer, in page points scaled to CSS pixels, in place of the layer that
	// fills them in. With the Select tool a click picks a field (Ctrl or Shift adds it), a
	// drag moves the fields picked, the handles of a field picked alone resize it, and a drag
	// from outside the fields frames those to pick. With a field tool a click makes a field
	// of the tool's size there, a drag one of the size dragged, and its name is typed next
	// to it. A move or a resize shows at once and is one undo step.
	import { untrack } from 'svelte';

	import { unturnPoint } from '#lib/features/annotations/geometry.ts';
	import type { Rotation } from '#lib/features/viewer/layout.ts';
	import type { DesignWidget } from '#lib/ipc/index.ts';
	import type { DocTab } from '#lib/stores/doc.svelte.ts';

	import type { PrepareState } from './prepare.svelte.ts';
	import { MIN_DRAG, clamp, clickBox, dragBox, kindLabel, widgetKey, type Box } from './prepare.ts';

	interface Props {
		tab: DocTab;
		prepare: PrepareState;
		index: number;
		/** CSS pixels per page point. */
		k: number;
		/** How far the page is turned on screen. */
		rotation: Rotation;
		/** The page's size, in points. */
		width: number;
		height: number;
	}

	let { tab, prepare, index, k, rotation, width, height }: Props = $props();

	const widgets = $derived(prepare.onPage(index));
	const placing = $derived(prepare.tool !== 'select');
	/** The one field picked, alone on this page: it has handles to resize it. */
	const alone = $derived(prepare.selection.length === 1 && prepare.selection[0]!.page === index ? prepare.selection[0]! : null);

	/** Smallest a field is resized to, in points. */
	const MIN_SIZE = 6;
	/** How far the pointer goes before a press on a field becomes a move, in CSS pixels. */
	const MOVE_SLOP = 3;
	/** Room the name box takes under a field, and its width, in points at zoom 1 (about). */
	const NAME_BOX_PT = 44;
	const NAME_BOX_WIDTH_PT = 270;

	type Handle = 'nw' | 'n' | 'ne' | 'e' | 'se' | 's' | 'sw' | 'w';
	const HANDLES: readonly Handle[] = ['nw', 'n', 'ne', 'e', 'se', 's', 'sw', 'w'];

	type Gesture =
		| { kind: 'place'; start: [number, number]; box: Box | null }
		| { kind: 'marquee'; start: [number, number]; box: Box | null; add: boolean; before: string[] }
		| { kind: 'move'; start: [number, number]; client: [number, number]; moved: boolean; from: { w: DesignWidget; box: Box }[] }
		| { kind: 'resize'; start: [number, number]; w: DesignWidget; box: Box; handle: Handle };

	let gesture = $state<Gesture | null>(null);
	/** Boxes while fields are moved or resized, before they are let go. */
	let dragged = $state.raw<Map<string, Box> | null>(null);
	let layer: HTMLDivElement | undefined = $state();

	/** The point of the page (view space, points) under the pointer. */
	function pointAt(event: PointerEvent | MouseEvent): [number, number] {
		const page = layer?.closest('.page');
		if (!page) return [0, 0];
		const r = page.getBoundingClientRect();
		const [x, y] = unturnPoint((event.clientX - r.left) / k, (event.clientY - r.top) / k, rotation, width, height);
		return [Math.min(width, Math.max(0, x)), Math.min(height, Math.max(0, y))];
	}

	function boxOf(w: DesignWidget): Box {
		return dragged?.get(widgetKey(w)) ?? prepare.boxOf(w);
	}

	function begin(event: PointerEvent, g: Gesture) {
		event.preventDefault();
		event.stopPropagation();
		layer?.setPointerCapture(event.pointerId);
		// The keys (Delete, the arrows) are for the fields: the viewer keeps the focus.
		tab.viewer?.focus();
		gesture = g;
	}

	function onLayerDown(event: PointerEvent) {
		if (event.button !== 0) return;
		const start = pointAt(event);
		if (placing) {
			if (prepare.refuse()) return;
			begin(event, { kind: 'place', start, box: null });
			return;
		}
		const add = event.ctrlKey || event.shiftKey || event.metaKey;
		begin(event, { kind: 'marquee', start, box: null, add, before: prepare.selected });
		if (!add) prepare.select([]);
	}

	function onFieldDown(event: PointerEvent, w: DesignWidget) {
		if (event.button !== 0 || placing) return;
		const add = event.ctrlKey || event.shiftKey || event.metaKey;
		prepare.pick(w, add);
		if (!prepare.isSelected(w) || !prepare.editable) {
			event.preventDefault();
			event.stopPropagation();
			tab.viewer?.focus();
			return;
		}
		// The fields picked on this page move together.
		const from = prepare.selection.filter((s) => s.page === index).map((s) => ({ w: s, box: prepare.boxOf(s) }));
		begin(event, { kind: 'move', start: pointAt(event), client: [event.clientX, event.clientY], moved: false, from });
	}

	function onHandleDown(event: PointerEvent, w: DesignWidget, handle: Handle) {
		if (event.button !== 0 || !prepare.editable) return;
		begin(event, { kind: 'resize', start: pointAt(event), w, box: prepare.boxOf(w), handle });
	}

	function onMove(event: PointerEvent) {
		const g = gesture;
		if (!g) return;
		const [x, y] = pointAt(event);
		switch (g.kind) {
			case 'place': {
				const [x0, y0] = g.start;
				const big = Math.abs(x - x0) >= MIN_DRAG || Math.abs(y - y0) >= MIN_DRAG;
				g.box = big && prepare.tool !== 'select' ? dragBox(prepare.tool, x0, y0, x, y, width, height) : null;
				gesture = { ...g };
				break;
			}
			case 'marquee': {
				const [x0, y0] = g.start;
				const box: Box = [Math.min(x0, x), Math.min(y0, y), Math.max(x0, x), Math.max(y0, y)];
				g.box = box;
				gesture = { ...g };
				const hit = widgets.filter((w) => intersects(prepare.boxOf(w), box)).map(widgetKey);
				prepare.select(g.add ? [...g.before, ...hit] : hit);
				break;
			}
			case 'move': {
				if (!g.moved && Math.hypot(event.clientX - g.client[0], event.clientY - g.client[1]) < MOVE_SLOP) return;
				g.moved = true;
				let dx = x - g.start[0];
				let dy = y - g.start[1];
				// Shift keeps the move straight across or down.
				if (event.shiftKey) {
					if (Math.abs(dx) > Math.abs(dy)) dy = 0;
					else dx = 0;
				}
				dragged = new Map(
					g.from.map(({ w, box }) => [widgetKey(w), clamp([box[0] + dx, box[1] + dy, box[2] + dx, box[3] + dy], width, height)])
				);
				break;
			}
			case 'resize': {
				dragged = new Map([[widgetKey(g.w), resized(g.box, g.handle, x - g.start[0], y - g.start[1])]]);
				break;
			}
		}
	}

	function onUp(event: PointerEvent) {
		const g = gesture;
		if (!g) return;
		gesture = null;
		layer?.releasePointerCapture(event.pointerId);
		switch (g.kind) {
			case 'place': {
				const kind = prepare.tool;
				if (kind === 'select') return;
				const box = g.box ?? clickBox(kind, g.start[0], g.start[1], width, height);
				if (!prepare.toolKept) prepare.tool = 'select';
				void prepare.add([{ page: index, kind, rect: box, name: null, join: null, props: null }], true);
				break;
			}
			case 'marquee':
				break;
			case 'move':
			case 'resize': {
				const boxes = dragged;
				dragged = null;
				if (!boxes) return;
				const rects = [...boxes].flatMap(([key, box]) => {
					const w = prepare.byKey.get(key);
					return w ? [{ w, box }] : [];
				});
				void prepare.setRects(rects, g.kind === 'move' ? 'move' : 'resize');
				break;
			}
		}
	}

	function onCancel() {
		gesture = null;
		dragged = null;
	}

	function onKey(event: KeyboardEvent) {
		// Esc while dragging drops the drag.
		if (event.key === 'Escape' && gesture) {
			event.preventDefault();
			event.stopPropagation();
			if (gesture.kind === 'marquee') prepare.select(gesture.before);
			onCancel();
		}
	}

	function intersects(a: Box, b: Box): boolean {
		return a[0] < b[2] && a[2] > b[0] && a[1] < b[3] && a[3] > b[1];
	}

	/** `b` with the side or corner `h` dragged by (dx, dy), kept on the page and no smaller
	 * than MIN_SIZE. */
	function resized(b: Box, h: Handle, dx: number, dy: number): Box {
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

	/** The cursor over handle `h`, as the page is turned on screen. */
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

	// ----- the name of a field just made -----

	let nameText = $state('');
	const naming = $derived(prepare.naming ? (widgets.find((w) => widgetKey(w) === prepare.naming) ?? null) : null);

	/** The field the box was opened for: its text starts as the field's name once. */
	let namedKey = '';
	$effect(() => {
		const key = naming ? widgetKey(naming) : '';
		if (key === namedKey) return;
		namedKey = key;
		if (naming) nameText = untrack(() => naming.name);
	});

	function nameBox(node: HTMLInputElement) {
		node.focus();
		// Once the field's name is in the box (the effect above), all of it is selected, so
		// typing replaces it.
		const frame = requestAnimationFrame(() => node.select());
		return () => cancelAnimationFrame(frame);
	}

	/** `w` is null when the box loses the focus as it closes (Enter, then the page focused). */
	async function commitName(w: DesignWidget | null) {
		if (!w || prepare.naming !== widgetKey(w)) return;
		prepare.naming = null;
		const name = nameText.trim();
		if (name && name !== w.name) await prepare.setProps([{ kind: 'name', value: name }], [w]);
		tab.viewer?.focus();
	}

	function onNameKey(event: KeyboardEvent, w: DesignWidget) {
		if (event.key === 'Enter') {
			event.preventDefault();
			void commitName(w);
		} else if (event.key === 'Escape') {
			event.preventDefault();
			event.stopPropagation();
			prepare.naming = null;
			tab.viewer?.focus();
		}
	}
</script>

<svelte:window onkeydowncapture={onKey} />

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
	bind:this={layer}
	class="absolute inset-0"
	class:cursor-crosshair={placing}
	class:cursor-default={!placing}
	data-form-design
	onpointerdown={onLayerDown}
	onpointermove={onMove}
	onpointerup={onUp}
	onpointercancel={onCancel}
>
	{#each widgets as w (widgetKey(w))}
		{@const b = boxOf(w)}
		{@const picked = prepare.isSelected(w)}
		<!-- svelte-ignore a11y_no_static_element_interactions -->
		<div
			class={['design-field', picked && 'design-field-picked', w.props.visibility === 'hidden' && 'design-field-hidden']}
			class:pointer-events-none={placing}
			class:cursor-move={picked && prepare.editable}
			style:left="{b[0] * k}px"
			style:top="{b[1] * k}px"
			style:width="{(b[2] - b[0]) * k}px"
			style:height="{(b[3] - b[1]) * k}px"
			data-design-field="{index}:{w.id}"
			onpointerdown={(event) => onFieldDown(event, w)}
			oncontextmenu={() => {
				if (!picked) prepare.pick(w, false);
			}}
			ondblclick={() => prepare.focusProperties()}
		>
			<span class="design-field-name" class:opacity-80={!picked}>{w.name}</span>
			<span class="sr-only">{kindLabel(w)}</span>
		</div>
	{/each}

	{#if alone && prepare.editable && !placing}
		{@const b = boxOf(alone)}
		{#each HANDLES as h (h)}
			{@const at = handleAt(b, h)}
			<!-- svelte-ignore a11y_no_static_element_interactions -->
			<div
				class="design-handle"
				style:left="{at[0] * k}px"
				style:top="{at[1] * k}px"
				style:cursor={handleCursor(h)}
				data-design-handle={h}
				onpointerdown={(event) => onHandleDown(event, alone, h)}
			></div>
		{/each}
	{/if}

	{#if gesture?.kind === 'place' || gesture?.kind === 'marquee'}
		{@const b = gesture.box}
		{#if b}
			<div
				class={gesture.kind === 'place' ? 'design-draft' : 'design-marquee'}
				style:left="{b[0] * k}px"
				style:top="{b[1] * k}px"
				style:width="{(b[2] - b[0]) * k}px"
				style:height="{(b[3] - b[1]) * k}px"
			></div>
		{/if}
	{/if}

	{#if naming}
		{@const b = boxOf(naming)}
		{@const below = b[3] + NAME_BOX_PT < height}
		<!-- Under the field it names, as Acrobat asks for a new field's name (over it, near the
		     page's foot). -->
		<div
			class="design-name-box"
			style:left="{Math.min(b[0], Math.max(0, width - NAME_BOX_WIDTH_PT)) * k}px"
			style:top={below ? `${b[3] * k + 4}px` : undefined}
			style:bottom={below ? undefined : `${(height - b[1]) * k + 4}px`}
			onpointerdown={(event) => event.stopPropagation()}
		>
			<label class="flex items-center gap-2 text-sm">
				{naming.kind === 'radio' ? 'Group name' : 'Field name'}
				<input
					class="field h-[26px] w-[180px]"
					bind:value={nameText}
					onkeydown={(event) => onNameKey(event, naming)}
					onblur={() => void commitName(naming)}
					spellcheck="false"
					{@attach nameBox}
				/>
			</label>
		</div>
	{/if}
</div>
