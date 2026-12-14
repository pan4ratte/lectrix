// Fill & Sign (section 6.15, ADR 0045): the state of the mode in which text, marks and a
// signature are put anywhere on the pages. The items are the document's own, written into
// its pages as Acrobat writes them, so there is nothing to apply: every change is an
// operation at once, one undo step each (section 7), and what the mode shows is read from
// Rust again at each new revision. This holds only what the mode adds: the tool, the style
// of what is placed next, the selection, the text being typed and items being moved until
// Rust has them.

import {
	findFormFields,
	getFillSignItems,
	toAppError,
	type FillSignEditInput,
	type FillSignItem,
	type FoundField,
	type NewFillSignItem
} from '#lib/ipc/index.ts';
import { app } from '#lib/stores/app.svelte.ts';
import type { DocTab } from '#lib/stores/doc.svelte.ts';

import { notifyFillSignRefused } from './actions.ts';
import { DEFAULTS, clampBox, itemKey, stepSize, type Box, type FillTool } from './fillsign.ts';

/** Text being typed on a page: a new item's, or an item's to change (`key`). */
export interface TextEdit {
	key: string | null;
	page: number;
	/** Its top-left corner, in page points. */
	x: number;
	y: number;
	size: number;
	color: string;
	charSpacing: number;
	detected: boolean;
	text: string;
}

/** The colour and size of what is placed next: Acrobat's black and a 12 pt font, then as the
 * user last chose them, for every document until Lectrix is closed. */
const style = $state({ color: '#000000', text: DEFAULTS.text as number, mark: DEFAULTS.mark as number, stroke: DEFAULTS.stroke as number });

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
	/** Items being moved or resized, where they are until Rust has them. */
	preview = $state.raw<Map<string, Box> | null>(null);
	/** Pages whose fields were looked for, by revision: where text and marks snap. */
	private found = new Map<number, { revision: number; fields: Promise<FoundField[]> }>();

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

	boxOf(item: FillSignItem): Box {
		return this.preview?.get(itemKey(item)) ?? (item.rect as Box);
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

	/** Whether nothing can be changed, telling the user why. */
	refuse(): boolean {
		if (app.refuseReadOnly(this.tab)) return true;
		if (this.editable) return false;
		notifyFillSignRefused();
		return true;
	}

	/** Applies one change after those before it; the items are read again before it
	 * resolves. Returns the id of the item made (0 for a change), or null if it failed. */
	private edit(edit: FillSignEditInput): Promise<number | null> {
		const run = async (): Promise<number | null> => {
			if (this.refuse()) return null;
			const change = await app.apply(this.tab, { kind: 'fillSign', edit });
			if (!change) return null;
			await this.refresh();
			return change.created ?? 0;
		};
		const next = this.queue.then(run, run);
		this.queue = next.catch(() => {});
		return next;
	}

	/** Places an item, and selects it. */
	async add(item: NewFillSignItem, initials = false): Promise<boolean> {
		const id = await this.edit({ kind: 'add', item, initials });
		if (id === null) return false;
		if (id > 0) this.selected = [itemKey({ page: item.page, id })];
		return true;
	}

	/** Starts typing new text at (x, y) on `page`, or into an item. */
	type(edit: Omit<TextEdit, 'color' | 'size'> & { size?: number }) {
		if (this.refuse()) return;
		this.editing = { color: style.color, size: style.text, ...edit };
	}

	/** Types in a text item: its text in an editor over it. */
	editText(item: FillSignItem) {
		if (item.kind !== 'text' || item.text === null || this.refuse()) return;
		this.selected = [itemKey(item)];
		this.editing = {
			key: itemKey(item),
			page: item.page,
			x: item.rect[0],
			y: item.rect[1],
			size: item.size,
			color: item.color,
			charSpacing: item.charSpacing,
			detected: false,
			text: item.text
		};
	}

	/** Writes the text typed: a new item, the item changed, or (empty) the item deleted. */
	async commitText(): Promise<void> {
		const e = this.editing;
		if (!e) return;
		this.editing = null;
		const text = e.text.replace(/\s+$/, '');
		if (e.key) {
			const item = this.byKey.get(e.key);
			if (!item || item.text === text) return;
			await this.edit({ kind: 'setText', page: item.page, id: item.id, text });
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
			detected: e.detected,
			ink: null
		});
	}

	/** Moves or resizes items: shown there at once, written as one undo step. */
	async setRects(rects: { item: FillSignItem; box: Box }[], resize: boolean): Promise<void> {
		const moved = rects.filter(({ item, box }) => box.some((v, i) => Math.abs(v - item.rect[i]!) > 0.01));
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
			const box: Box = [b[0] + dx, b[1] + dy, b[2] + dx, b[3] + dy];
			return { item, box: size ? clampBox(box, size.width, size.height) : box };
		});
		await this.setRects(rects, false);
	}

	/** The colour of what is placed next, and of the items selected. */
	async setColor(color: string): Promise<void> {
		style.color = color;
		// A signature keeps the colour it was placed in; text Rust can't read back can't be
		// drawn anew.
		const items = this.selection.filter((i) => i.kind !== 'signature' && !(i.kind === 'text' && i.text === null) && i.color !== color);
		if (!items.length) return;
		await this.edit({ kind: 'setStyle', items: items.map(({ page, id }) => ({ page, id })), size: null, color });
	}

	/** A+ (1) and A− (-1): the items selected one size larger or smaller, each by its kind;
	 * with none selected, what the tool places next. */
	async stepSize(direction: 1 | -1): Promise<void> {
		const items = this.selection;
		if (!items.length) {
			const kind = this.tool === 'line' || this.tool === 'oval' ? 'line' : this.tool === 'text' || this.tool === 'date' ? 'text' : 'check';
			const next = stepSize(kind, this.sizeFor(this.tool), direction);
			if (kind === 'text') style.text = next;
			else if (kind === 'line') style.stroke = next;
			else style.mark = next;
			if (this.editing) this.editing.size = stepSize('text', this.editing.size, direction);
			return;
		}
		// One step each, as one undo step per size: items of one size change together.
		const bySize = new Map<number, FillSignItem[]>();
		for (const item of items) {
			if (item.kind === 'text' && item.text === null) continue;
			const size = item.kind === 'signature' ? item.rect[3] - item.rect[1] : item.size;
			const next = stepSize(item.kind, size, direction);
			if (Math.abs(next - size) < 0.01) continue;
			bySize.set(next, [...(bySize.get(next) ?? []), item]);
			if (item.kind === 'text') style.text = next;
			else if (item.kind === 'line' || item.kind === 'oval') style.stroke = next;
			else if (item.kind !== 'signature') style.mark = next;
		}
		for (const [size, group] of bySize) {
			await this.edit({ kind: 'setStyle', items: group.map(({ page, id }) => ({ page, id })), size, color: null });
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
