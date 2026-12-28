// Fill & Sign (section 6.15, ADR 0045): the state of the mode in which text, marks and a
// signature are put anywhere on the pages. The items are the document's own, written into
// its pages as Acrobat writes them, so there is nothing to apply: every change is an
// operation at once, one undo step each (section 7), and what the mode shows is read from
// Rust again at each new revision. This holds only what the mode adds: the tool, the style
// of what is placed next, the selection, the text being typed and items being moved or
// turned until Rust has them.

import { tick } from 'svelte';

import {
	copyFillSignItems,
	findFormFields,
	getFillSignItems,
	getWritingLines,
	pasteFillSignItems,
	toAppError,
	type FillSignEditInput,
	type FillSignItem,
	type FoundField,
	type NewFillSignItem
} from '#lib/ipc/index.ts';
import { app } from '#lib/stores/app.svelte.ts';
import type { DocTab } from '#lib/stores/doc.svelte.ts';

import { notifyFillSignRefused, notifyNothingToPaste } from './actions.ts';
import { DEFAULTS, clampBox, fieldUnder, itemKey, moveFrame, normalAngle, stepSize, turnPoint, type Box, type FillTool, type WritingLine } from './fillsign.ts';

/** Text being typed on a page: a new item's, or an item's to change (`key`). */
export interface TextEdit {
	key: string | null;
	page: number;
	/** Its top-left corner, in page points, where it stands turned by `angle`. */
	x: number;
	y: number;
	/** Its font size as typed: `base`, made smaller if the text would run past `room`. */
	size: number;
	/** The size it has when it fits. */
	base: number;
	/** How long its lines may be, in points, on the line or field it was put on; null for
	 * no limit. */
	room: number | null;
	/** Degrees clockwise. */
	angle: number;
	color: string;
	/** Its font ([`FillSignItem.font`]): "Helvetica", "Times", "Courier" or an installed
	 * family. */
	font: string;
	charSpacing: number;
	detected: boolean;
	text: string;
}

/** Items lifted off their page (section 6.15): while they are dragged or turned, each page
 * they are on shows itself without them, and them alone over it, moved, resized and turned
 * with their outlines, until the page shows them where they went. */
export interface Lift {
	id: number;
	/** The items as they were, by key. */
	from: Map<string, FillSignItem>;
	/** The revision the page was drawn without them at. */
	revision: number;
	/** The revision their change made, once Rust has it: the lift ends on each page once
	 * the page is drawn at it. */
	until: number | null;
	/** Each page's images, loaded (true) or failed: the pages' layers load them. */
	ready: Map<number, Promise<boolean>>;
}

let lifts = 0;

/** The colour and size of what is placed next: Acrobat's black and a 12 pt font, then as the
 * user last chose them, for every document until Lectrix is closed. */
const style = $state({
	color: '#000000',
	font: 'Helvetica',
	text: DEFAULTS.text as number,
	mark: DEFAULTS.mark as number,
	stroke: DEFAULTS.stroke as number
});

/** The fonts picked lately, the last first, for every document until Lectrix closes. */
const recentFonts = $state<string[]>([]);
const RECENT_FONTS = 5;

/** How long a quarter turn from the bar or the menu takes to show. */
export const TURN_MS = 140;

/** How far items pasted onto the page they were copied from go lower and to the right. */
const PASTE_OFFSET = 12;

/** The last copy, in any document: the document makes the clip, so Ctrl+V pressed right
 * after Ctrl+C waits for it rather than reading what was on the clipboard before. */
let copying: Promise<boolean> = Promise.resolve(true);

export class FillSignState {
	readonly tab: DocTab;
	/** The items as last read from Rust, and the revision they were read at. */
	items = $state.raw<FillSignItem[]>([]);
	private revision = -1;
	/** What the pointer does on the pages; Add text to start with, as in Acrobat. */
	tool = $state<FillTool>('text');
	/** The selected items' keys ("page:id"). */
	selected = $state.raw<string[]>([]);
	/** Text being typed, or null. */
	editing = $state<TextEdit | null>(null);
	/** Items being moved or resized, their frames (before their turn) until Rust has them. */
	preview = $state.raw<Map<string, Box> | null>(null);
	/** Items being turned, their angles until Rust has them (not normalized, so a quarter
	 * turn shows as one). */
	turning = $state.raw<Map<string, number> | null>(null);
	/** Items lifted off their pages, or null. */
	lift = $state.raw<Lift | null>(null);
	/** A quarter turn is being shown, eased. */
	animating = $state(false);
	/** Pages whose fields were looked for, by revision: where text and marks snap. */
	private found = new Map<number, { revision: number; fields: Promise<FoundField[]> }>();
	/** Pages whose lines to write on were looked for, by revision. */
	private lines = new Map<number, { revision: number; lines: Promise<WritingLine[]> }>();

	byKey = $derived(new Map(this.items.map((i) => [itemKey(i), i])));
	selection = $derived(this.selected.map((k) => this.byKey.get(k)).filter((i): i is FillSignItem => i !== undefined));

	/** Edits run one after another. */
	private queue: Promise<unknown> = Promise.resolve();
	private reading: { revision: number; read: Promise<void> } | null = null;

	constructor(tab: DocTab) {
		this.tab = tab;
		void this.refresh();
	}

	/** Items can be placed and changed: the document allows changing annotations, and it is
	 * not open for reading only. */
	get editable(): boolean {
		return this.tab.flags.canAnnotate;
	}

	get color(): string {
		return style.color;
	}

	/** The font of text placed next. */
	get font(): string {
		return style.font;
	}

	/** The fonts picked lately, the last first. */
	get recentFonts(): readonly string[] {
		return recentFonts;
	}

	/** The size of what `tool` places next. */
	sizeFor(tool: FillTool): number {
		switch (tool) {
			case 'text':
			case 'date':
				return style.text;
			case 'line':
			case 'oval':
				return style.stroke;
			default:
				return style.mark;
		}
	}

	/** Reads the items again if the document has a newer revision than the one shown. */
	refresh(): Promise<void> {
		const revision = this.tab.state.revision;
		if (this.revision === revision) return Promise.resolve();
		if (this.reading?.revision === revision) return this.reading.read;
		const read = (async () => {
			try {
				const got = await getFillSignItems(this.tab.id);
				if (this.tab.fillSign !== this || got.revision !== this.tab.state.revision) return;
				this.items = got.items;
				this.revision = got.revision;
				const keys = new Set(got.items.map(itemKey));
				if (this.selected.some((k) => !keys.has(k))) this.selected = this.selected.filter((k) => keys.has(k));
				if (this.editing?.key && !keys.has(this.editing.key)) this.editing = null;
			} catch (e) {
				app.showError(toAppError(e));
			} finally {
				if (this.reading?.revision === revision) this.reading = null;
			}
		})();
		this.reading = { revision, read };
		return read;
	}

	onPage(page: number): FillSignItem[] {
		return this.items.filter((i) => i.page === page);
	}

	/** An item's frame: its box before its turn, where it is being dragged to, if it is. */
	boxOf(item: FillSignItem): Box {
		return this.preview?.get(itemKey(item)) ?? (item.frame as Box);
	}

	/** An item's angle, where it is being turned to, if it is. */
	angleOf(item: FillSignItem): number {
		return this.turning?.get(itemKey(item)) ?? item.angle;
	}

	isSelected(item: FillSignItem): boolean {
		return this.selected.includes(itemKey(item));
	}

	select(keys: string[]) {
		this.selected = [...new Set(keys)];
	}

	pick(item: FillSignItem, add: boolean) {
		const key = itemKey(item);
		if (!add) {
			if (!this.selected.includes(key)) this.selected = [key];
			return;
		}
		this.selected = this.selected.includes(key) ? this.selected.filter((k) => k !== key) : [...this.selected, key];
	}

	selectAll() {
		this.selected = this.items.map(itemKey);
	}

	/** The fields found on `page`, where text and marks snap; found once a revision. */
	fieldsOn(page: number): Promise<FoundField[]> {
		const revision = this.tab.state.revision;
		const known = this.found.get(page);
		if (known?.revision === revision) return known.fields;
		const fields = findFormFields(this.tab.id, page, 1).then(
			(found) => found.fields.filter((f) => f.page === page),
			() => []
		);
		this.found.set(page, { revision, fields });
		return fields;
	}

	/** The lines to write on that `page` draws, where text snaps when no field is found
	 * there; read once a revision. */
	linesOn(page: number): Promise<WritingLine[]> {
		const revision = this.tab.state.revision;
		const known = this.lines.get(page);
		if (known?.revision === revision) return known.lines;
		const lines = getWritingLines(this.tab.id, page).then(
			(got) => got.lines.map((l) => [l[0], l[1], l[2]] as const),
			() => []
		);
		this.lines.set(page, { revision, lines });
		return lines;
	}

	/** Whether nothing can be changed, telling the user why. */
	refuse(): boolean {
		if (app.refuseReadOnly(this.tab)) return true;
		if (this.editable) return false;
		notifyFillSignRefused(this.tab);
		return true;
	}

	/** Applies one change after those before it; the items are read again before it
	 * resolves. Returns the keys of the items made, or null if it failed. */
	private edit(edit: FillSignEditInput): Promise<string[] | null> {
		const run = async (): Promise<string[] | null> => {
			if (this.refuse()) return null;
			const change = await app.apply(this.tab, { kind: 'fillSign', edit });
			if (!change) return null;
			await this.refresh();
			return change.createdWidgets.map(itemKey);
		};
		const next = this.queue.then(run, run);
		this.queue = next.catch(() => {});
		return next;
	}

	/** Places an item, and selects it. */
	async add(item: NewFillSignItem, initials = false): Promise<boolean> {
		const made = await this.edit({ kind: 'add', item, initials });
		if (made === null) return false;
		if (made.length) this.selected = made;
		return true;
	}

	/** Starts typing new text at (x, y) on `page`, or into an item. */
	type(edit: Omit<TextEdit, 'color' | 'font' | 'size' | 'base' | 'angle'> & { size?: number }) {
		if (this.refuse()) return;
		const size = edit.size ?? style.text;
		this.editing = { color: style.color, font: style.font, angle: 0, ...edit, size, base: size };
	}

	/** Types in a text item: its text in an editor over it, turned as it is. On a field
	 * found on the page, the text is kept to the field's width as it is typed. */
	editText(item: FillSignItem) {
		if (item.kind !== 'text' || item.text === null || this.refuse()) return;
		this.selected = [itemKey(item)];
		const [x0, y0, x1, y1] = item.frame;
		const corner = turnPoint(x0, y0, (x0 + x1) / 2, (y0 + y1) / 2, item.angle);
		const edit: TextEdit = {
			key: itemKey(item),
			page: item.page,
			x: corner[0],
			y: corner[1],
			size: item.size,
			base: item.size,
			room: null,
			angle: item.angle,
			color: item.color,
			font: item.font ?? 'Helvetica',
			charSpacing: item.charSpacing,
			detected: item.detected,
			text: item.text
		};
		this.editing = edit;
		if (!item.detected) return;
		void this.fieldsOn(item.page).then((fields) => {
			const under = fieldUnder(fields, item);
			const e = this.editing;
			if (!under || !e || e.key !== edit.key) return;
			e.room = under.room;
			// Shrunk to fit before, it grows back as far as the field lets text be placed.
			e.base = Math.max(item.size, Math.min(under.size, style.text));
		});
	}

	/** Writes the text typed: a new item, the item changed, or (empty) the item deleted. */
	async commitText(): Promise<void> {
		const e = this.editing;
		if (!e) return;
		this.editing = null;
		const text = e.text.replace(/\s+$/, '');
		if (e.key) {
			const item = this.byKey.get(e.key);
			const resized = item !== undefined && Math.abs(item.size - e.size) > 0.01;
			if (!item || (item.text === text && !resized)) return;
			await this.edit({ kind: 'setText', page: item.page, id: item.id, text, size: resized ? e.size : null });
			return;
		}
		if (!text.trim()) return;
		await this.add({
			page: e.page,
			kind: 'text',
			rect: [e.x, e.y, e.x, e.y],
			text,
			size: e.size,
			color: e.color,
			charSpacing: e.charSpacing,
			font: e.font,
			detected: e.detected,
			ink: null
		});
	}

	/** Moves or resizes items to new frames: shown there at once, written as one undo
	 * step. */
	async setRects(rects: { item: FillSignItem; box: Box }[], resize: boolean): Promise<void> {
		const moved = rects.filter(({ item, box }) => box.some((v, i) => Math.abs(v - item.frame[i]!) > 0.01));
		if (!moved.length) return;
		const preview = new Map(this.preview ?? []);
		for (const { item, box } of moved) preview.set(itemKey(item), box);
		this.preview = preview;
		try {
			await this.edit({
				kind: 'setRects',
				rects: moved.map(({ item, box }) => ({ page: item.page, id: item.id, rect: box })),
				resize
			});
		} finally {
			if (this.preview) {
				const left = new Map(this.preview);
				for (const { item, box } of moved) if (left.get(itemKey(item)) === box) left.delete(itemKey(item));
				this.preview = left.size ? left : null;
			}
		}
	}

	/** Moves the selected items by (dx, dy) points, each kept on its page. */
	async nudge(dx: number, dy: number): Promise<void> {
		const rects = this.selection.map((item) => {
			const size = this.tab.pages[item.page];
			const b = this.boxOf(item);
			const box: Box = size ? moveFrame(b, item.angle, dx, dy, size.width, size.height) : [b[0] + dx, b[1] + dy, b[2] + dx, b[3] + dy];
			return { item, box };
		});
		await this.setRects(rects, false);
	}

	/** Turns items to new angles round their centres: shown at once, one undo step. Items
	 * drawn slanted or mirrored can't be turned and are left as they are. With `shown`, a
	 * turn being eased: the angles shown are kept until it has ended too, and the easing
	 * stops with them, so an angle Rust gives back as another (270° as -90°) never eases
	 * the long way round. */
	async rotate(turns: { item: FillSignItem; angle: number }[], shown?: Promise<unknown>): Promise<void> {
		const changed = turns
			.filter(({ item }) => item.turnable)
			.filter(({ item, angle }) => Math.abs(normalAngle(angle - item.angle)) > 0.01);
		if (!changed.length) {
			this.animating = false;
			return;
		}
		const turning = new Map(this.turning ?? []);
		for (const { item, angle } of changed) turning.set(itemKey(item), angle);
		this.turning = turning;
		try {
			await this.edit({ kind: 'rotate', items: changed.map(({ item, angle }) => ({ page: item.page, id: item.id, angle: normalAngle(angle) })) });
		} finally {
			if (shown) {
				await shown;
				this.animating = false;
			}
			if (this.turning) {
				const left = new Map(this.turning);
				for (const { item, angle } of changed) if (left.get(itemKey(item)) === angle) left.delete(itemKey(item));
				this.turning = left.size ? left : null;
			}
		}
	}

	/** The items selected turned a quarter clockwise (90) or counter-clockwise (-90),
	 * shown turning (lifted off their pages, so their drawings turn with their outlines),
	 * unless motion is reduced. */
	async rotateBy(degrees: number): Promise<void> {
		const items = this.selection.filter((i) => i.turnable);
		if (!items.length || this.refuse()) return;
		const turns = items.map((item) => ({ item, angle: item.angle + degrees }));
		if (matchMedia('(prefers-reduced-motion: reduce)').matches) {
			await this.rotate(turns);
			return;
		}
		const lift = this.liftItems(items);
		// The pages' layers start loading the images as the lift shows; they are awaited a
		// moment, then the turn shows with or without them.
		await tick();
		await Promise.race([Promise.all(lift.ready.values()), new Promise((r) => setTimeout(r, 400))]);
		this.animating = true;
		await this.rotate(turns, new Promise((r) => setTimeout(r, TURN_MS + 20)));
		this.land(lift);
	}

	/** Lifts `items` off their pages (see [`Lift`]); one lift at a time. */
	liftItems(items: readonly FillSignItem[]): Lift {
		const lift: Lift = {
			id: ++lifts,
			from: new Map(items.map((i) => [itemKey(i), i])),
			revision: this.tab.state.revision,
			until: null,
			ready: new Map()
		};
		this.lift = lift;
		return lift;
	}

	/** The change of the items `lift` lifted is done (or came to nothing): they stay lifted
	 * until their pages show the revision it made. */
	land(lift: Lift) {
		if (this.lift?.id !== lift.id) return;
		const revision = this.tab.state.revision;
		if (revision === lift.revision) {
			this.lift = null;
			return;
		}
		this.lift = { ...lift, until: revision };
		// In case a page never draws it (scrolled away meanwhile).
		setTimeout(() => {
			if (this.lift?.id === lift.id) this.lift = null;
		}, 3000);
	}

	/** Ctrl+C: the items selected on the system clipboard, for pasting into any document, in
	 * any window or another Lectrix; whether they got there. */
	copy(): Promise<boolean> {
		const items = this.selection;
		if (!items.length) return Promise.resolve(false);
		const copied = copyFillSignItems(
			this.tab.id,
			items.map(({ page, id }) => ({ page, id }))
		).then(
			() => true,
			(e: unknown) => {
				app.showError(toAppError(e));
				return false;
			}
		);
		copying = copied;
		return copied;
	}

	/** Ctrl+X: copied, then deleted. */
	async cut(): Promise<void> {
		if (await this.copy()) await this.remove();
	}

	/** Ctrl+V: the items on the clipboard on `page` (the one in view), where they were on
	 * theirs (a little lower and to the right on the page they were copied from), kept on
	 * the page, selected. */
	async paste(page = this.tab.currentPage): Promise<void> {
		if (this.refuse()) return;
		// A copy still on its way (the document makes it) lands first.
		await copying;
		let clip;
		try {
			clip = await pasteFillSignItems();
		} catch (e) {
			app.showError(toAppError(e));
			return;
		}
		if (!clip) {
			notifyNothingToPaste();
			return;
		}
		const size = this.tab.pages[page];
		if (!size || this.tab.fillSign !== this || !clip.rects.length) return;
		const offset = clip.doc === this.tab.id && clip.page === page ? PASTE_OFFSET : 0;
		// The items as a group, moved by the offset as far as the group stays on the page.
		const group: Box = [
			Math.min(...clip.rects.map((r) => r[0])),
			Math.min(...clip.rects.map((r) => r[1])),
			Math.max(...clip.rects.map((r) => r[2])),
			Math.max(...clip.rects.map((r) => r[3]))
		];
		const moved: Box = [group[0] + offset, group[1] + offset, group[2] + offset, group[3] + offset];
		const kept = clampBox(moved, size.width, size.height);
		const made = await this.edit({ kind: 'paste', page, data: clip.data, dx: kept[0] - group[0], dy: kept[1] - group[1] });
		if (made?.length) this.selected = made;
	}

	/** The colour of what is placed next, and of the items selected. */
	async setColor(color: string): Promise<void> {
		style.color = color;
		// A signature keeps the colour it was placed in; text Rust can't read back can't be
		// drawn anew.
		const items = this.selection.filter((i) => i.kind !== 'signature' && !(i.kind === 'text' && i.text === null) && i.color !== color);
		if (!items.length) return;
		await this.edit({ kind: 'setStyle', items: items.map(({ page, id }) => ({ page, id })), size: null, color, font: null });
	}

	/** The font of text placed next, of the text being typed and of the text items
	 * selected (text in boxes stays in Courier, a letter in each). */
	async setFont(font: string): Promise<void> {
		style.font = font;
		const recent = [font, ...recentFonts.filter((f) => f !== font)].slice(0, RECENT_FONTS);
		recentFonts.splice(0, recentFonts.length, ...recent);
		const e = this.editing;
		if (e) e.font = font;
		const items = this.selection.filter((i) => i.kind === 'text' && i.text !== null && i.charSpacing === 0 && i.font !== font);
		if (!items.length) return;
		await this.edit({ kind: 'setStyle', items: items.map(({ page, id }) => ({ page, id })), size: null, color: null, font });
	}

	/** A+ (1) and A− (-1): the items selected one size larger or smaller, each by its kind;
	 * with none selected, what the tool places next. */
	async stepSize(direction: 1 | -1): Promise<void> {
		const items = this.selection;
		if (!items.length || this.editing) {
			const kind = this.tool === 'line' || this.tool === 'oval' ? 'line' : this.tool === 'text' || this.tool === 'date' ? 'text' : 'check';
			const e = this.editing;
			if (e) {
				// The text being typed: its size, as far as its line lets it grow.
				e.base = stepSize('text', e.base, direction);
				style.text = e.base;
				return;
			}
			const next = stepSize(kind, this.sizeFor(this.tool), direction);
			if (kind === 'text') style.text = next;
			else if (kind === 'line') style.stroke = next;
			else style.mark = next;
			return;
		}
		// One step each, as one undo step per size: items of one size change together.
		const bySize = new Map<number, FillSignItem[]>();
		for (const item of items) {
			if (item.kind === 'text' && item.text === null) continue;
			const size = item.kind === 'signature' ? item.frame[3] - item.frame[1] : item.size;
			const next = stepSize(item.kind, size, direction);
			if (Math.abs(next - size) < 0.01) continue;
			bySize.set(next, [...(bySize.get(next) ?? []), item]);
			if (item.kind === 'text') style.text = next;
			else if (item.kind === 'line' || item.kind === 'oval') style.stroke = next;
			else if (item.kind !== 'signature') style.mark = next;
		}
		for (const [size, group] of bySize) {
			await this.edit({ kind: 'setStyle', items: group.map(({ page, id }) => ({ page, id })), size, color: null, font: null });
		}
	}

	/** Deletes the items selected. */
	async remove(items: readonly FillSignItem[] = this.selection): Promise<void> {
		if (!items.length) return;
		const keys = new Set(items.map(itemKey));
		if ((await this.edit({ kind: 'delete', items: items.map(({ page, id }) => ({ page, id })) })) !== null) {
			this.selected = this.selected.filter((k) => !keys.has(k));
		}
	}
}

