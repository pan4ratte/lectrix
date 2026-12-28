// Prepare form (section 6.15, ADR 0040): the state of the mode in which a document's form
// fields are made, moved, resized, changed and deleted. The fields are the document's own,
// so there is nothing to apply: every change is an operation at once, one undo step each
// (section 7), and what the mode shows is read from Rust again at each new revision. This
// holds only what the mode adds: the tool, the selection, a field being moved or resized
// until Rust has it and the dialogs. Copied fields go on the system clipboard, through Rust.

import {
	copyFormFields,
	findFormFields,
	getFormDesign,
	pasteFormFields,
	toAppError,
	type DesignWidget,
	type FieldEditInput,
	type FormDesign,
	type FormEditInput,
	type FoundField,
	type NewFieldInput,
	type RectChange,
	type TabOrder
} from '#lib/ipc/index.ts';
import { app } from '#lib/stores/app.svelte.ts';
import type { DocTab } from '#lib/stores/doc.svelte.ts';

import { notifyFieldsFound, notifyFormChangeRefused, notifyNoFieldsFound, notifyNoFieldsToPaste, toldXfaRemoved } from './actions.ts';
import { clamp, copyFields, gridBoxes, newKindOf, pastedFields, widgetKey, type Box, type PrepareTool } from './prepare.ts';

/** How far a pasted field lies from where it was copied on the same page, in points. */
const PASTE_OFFSET = 12;
/** Pages Find fields looks at per call, so that its progress shows and it can stop. */
const FIND_CHUNK = 4;

/** Find fields at work: pages looked at of all, and whether it was asked to stop. */
export interface Finding {
	done: number;
	total: number;
	stopped: boolean;
}

export class PrepareState {
	readonly tab: DocTab;
	/** The form as last read from Rust, or null until it is. */
	design = $state.raw<FormDesign | null>(null);
	/** What the pointer does on the pages. */
	tool = $state<PrepareTool>('select');
	/** The tool stays picked after a field is made (double-click on it, or Ctrl+click). */
	toolKept = $state(false);
	/** The selected widgets' keys ("page:id"), the first picked first: aligning and sizing
	 * follow it. */
	selected = $state.raw<string[]>([]);
	/** The widget whose name is typed in a box on the page, just after it was made. */
	naming = $state<string | null>(null);
	/** Fields being moved or resized, where they are until Rust has them. */
	preview = $state.raw<Map<string, Box> | null>(null);
	/** The Fields pane lists the fields by name, page by page in Tab order, or those that
	 * calculate in the calculation order. */
	sort = $state<'name' | 'tab' | 'calc'>('tab');
	/** A dialog of the mode that is open. */
	dialog = $state<'duplicate' | 'copies' | null>(null);
	/** Counts the requests to put the focus in the field's properties (a double-click). */
	propertiesFocus = $state(0);
	/** Find fields at work, or null. */
	finding = $state.raw<Finding | null>(null);
	/** Find fields ran by itself for a form without fields; it does once a mode. */
	private foundOnOpen = false;

	widgets = $derived(this.design?.widgets ?? []);
	byKey = $derived(new Map(this.widgets.map((w) => [widgetKey(w), w])));
	/** The selected widgets, the first picked first. */
	selection = $derived(this.selected.map((key) => this.byKey.get(key)).filter((w): w is DesignWidget => w !== undefined));
	/** The fields of the selected widgets (a field with several widgets once). */
	selectedFields = $derived(new Set(this.selection.map((w) => w.field)));
	/** The fields that calculate, in the form's calculation order: each by its first widget. */
	calcOrder = $derived.by(() => {
		const first = new Map<number, DesignWidget>();
		for (const w of this.widgets) if (!first.has(w.field)) first.set(w.field, w);
		return (this.design?.calculationOrder ?? []).map((f) => first.get(f)).filter((w): w is DesignWidget => w !== undefined);
	});

	/** Edits run one after another, each on the design as it is when it runs. */
	private queue: Promise<unknown> = Promise.resolve();
	/** The revision being read, and the read. */
	private reading: { revision: number; read: Promise<void> } | null = null;

	constructor(tab: DocTab) {
		this.tab = tab;
		void this.refresh();
	}

	/** The fields can be changed: the document allows changing annotations and it is not
	 * open for reading only. */
	get editable(): boolean {
		return this.tab.flags.canAnnotate;
	}

	/** Reads the form again if the document has a newer revision than the one shown. */
	refresh(): Promise<void> {
		const revision = this.tab.state.revision;
		if (this.design?.revision === revision) return Promise.resolve();
		if (this.reading?.revision === revision) return this.reading.read;
		const read = (async () => {
			try {
				const design = await getFormDesign(this.tab.id);
				// (Undo and redo go back to a revision's number, so a read is current when it is
				// of the revision the document has now, not when its number is the highest.)
				if (this.tab.prepare !== this || design.revision !== this.tab.state.revision) return;
				this.design = design;
				// A document without fields: its fields are looked for at once, as Acrobat does.
				if (!this.foundOnOpen) {
					this.foundOnOpen = true;
					if (!design.widgets.length && this.editable && !this.tab.readOnly) void this.find(true);
				}
				const keys = new Set(design.widgets.map(widgetKey));
				if (this.selected.some((k) => !keys.has(k))) this.selected = this.selected.filter((k) => keys.has(k));
				if (this.naming && !keys.has(this.naming)) this.naming = null;
			} catch (e) {
				app.showError(toAppError(e));
			} finally {
				if (this.reading?.revision === revision) this.reading = null;
			}
		})();
		this.reading = { revision, read };
		return read;
	}

	/** The widgets on `page`, in Tab order. */
	onPage(page: number): DesignWidget[] {
		return this.widgets.filter((w) => w.page === page);
	}

	/** Where a widget is shown: moved or resized, or where Rust has it. */
	boxOf(w: DesignWidget): Box {
		return this.preview?.get(widgetKey(w)) ?? (w.rect as Box);
	}

	isSelected(w: DesignWidget): boolean {
		return this.selected.includes(widgetKey(w));
	}

	/** Puts the focus on the properties of the field picked, in the Fields pane. */
	focusProperties() {
		this.propertiesFocus++;
	}

	select(keys: string[]) {
		this.selected = [...new Set(keys)];
	}

	/** A click on a widget: alone, or with Ctrl or Shift added to the selection (or taken
	 * out of it). */
	pick(w: DesignWidget, add: boolean) {
		const key = widgetKey(w);
		if (!add) {
			if (!this.selected.includes(key)) this.selected = [key];
			return;
		}
		this.selected = this.selected.includes(key) ? this.selected.filter((k) => k !== key) : [...this.selected, key];
	}

	selectAll() {
		this.selected = this.widgets.map(widgetKey);
	}

	/** Every widget of the selected fields, so that a change of a field reaches all of them. */
	private targets(widgets: readonly DesignWidget[] = this.selection) {
		return widgets.map((w) => ({ page: w.page, id: w.id }));
	}

	/** Applies one change, after those before it; the design is read again before it
	 * resolves. Returns the widgets it made, or null if it was refused or failed. */
	private edit(edit: FormEditInput): Promise<string[] | null> {
		const run = async (): Promise<string[] | null> => {
			if (!this.refuse()) {
				const change = await app.apply(this.tab, { kind: 'editForm', edit });
				if (change) {
					if (change.xfaRemoved) toldXfaRemoved(this.tab);
					await this.refresh();
					return change.createdWidgets.map(widgetKey);
				}
			}
			return null;
		};
		const next = this.queue.then(run, run);
		this.queue = next.catch(() => {});
		return next;
	}

	/** Whether the fields can't be changed, telling the user why. */
	refuse(): boolean {
		if (app.refuseReadOnly(this.tab)) return true;
		if (this.editable) return false;
		notifyFormChangeRefused(this.tab);
		return true;
	}

	/** Makes fields, and selects them; `name` the first for its name to be typed on the page. */
	async add(fields: NewFieldInput[], name = false): Promise<string[] | null> {
		const made = await this.edit({ kind: 'addFields', fields });
		if (made?.length) {
			this.selected = made;
			if (name && made.length === 1) this.naming = made[0]!;
		}
		return made;
	}

	/** Find fields: looks at every page for the fields its lines, boxes and labels ask for,
	 * and makes them as one undo step. `auto`, when it runs by itself as the mode starts:
	 * finding none then says nothing, and a change made meanwhile drops what it found. */
	async find(auto = false): Promise<void> {
		if (this.finding || (!auto && this.refuse())) return;
		const total = this.tab.pageCount;
		const revision = this.tab.state.revision;
		let run: Finding = { done: 0, total, stopped: false };
		this.finding = run;
		const found: FoundField[] = [];
		try {
			for (let start = 0; start < total; start += FIND_CHUNK) {
				const chunk = await findFormFields(this.tab.id, start, FIND_CHUNK);
				if (this.finding !== run || this.tab.prepare !== this) return;
				found.push(...chunk.fields);
				run = { ...run, done: Math.min(total, start + FIND_CHUNK) };
				this.finding = run;
			}
		} catch (e) {
			app.showError(toAppError(e));
			return;
		} finally {
			if (this.finding === run) this.finding = null;
		}
		if (this.tab.prepare !== this || (auto && this.tab.state.revision !== revision)) return;
		if (!found.length) {
			if (!auto) notifyNoFieldsFound();
			return;
		}
		const made = await this.edit({ kind: 'addFound', fields: found });
		if (made?.length) {
			const pages = new Set(found.map((f) => f.page)).size;
			notifyFieldsFound(made.length, pages, app.undoAction(this.tab));
		}
	}

	/** Stops Find fields: what it found so far is dropped. */
	stopFinding() {
		this.finding = null;
	}

	/** Moves or resizes widgets: shown there at once, written as one undo step. */
	async setRects(rects: { w: DesignWidget; box: Box }[], change: RectChange): Promise<void> {
		const moved = rects.filter(({ w, box }) => box.some((v, i) => Math.abs(v - w.rect[i]!) > 0.01));
		if (!moved.length) return;
		const preview = new Map(this.preview ?? []);
		for (const { w, box } of moved) preview.set(widgetKey(w), box);
		this.preview = preview;
		try {
			await this.edit({
				kind: 'setRects',
				rects: moved.map(({ w, box }) => ({ page: w.page, id: w.id, rect: box })),
				change
			});
		} finally {
			if (this.preview) {
				const left = new Map(this.preview);
				for (const { w, box } of moved) if (left.get(widgetKey(w)) === box) left.delete(widgetKey(w));
				this.preview = left.size ? left : null;
			}
		}
	}

	/** Changes properties of `widgets` (the selection), as one undo step. */
	setProps(edits: FieldEditInput[], widgets: readonly DesignWidget[] = this.selection): Promise<string[] | null> {
		if (!widgets.length || !edits.length) return Promise.resolve(null);
		return this.edit({ kind: 'setProperties', targets: this.targets(widgets), edits });
	}

	/** Deletes the selected widgets (a field with no widget left goes with its last). */
	async remove(widgets: readonly DesignWidget[] = this.selection): Promise<void> {
		if (!widgets.length) return;
		const keys = new Set(widgets.map(widgetKey));
		if ((await this.edit({ kind: 'delete', widgets: this.targets(widgets) })) !== null) {
			this.selected = this.selected.filter((k) => !keys.has(k));
		}
	}

	/** Puts a widget of the selected field on other pages, where it is on its own, as more
	 * widgets of the same field (Acrobat's Duplicate across pages). */
	async duplicate(pages: number[]): Promise<void> {
		const w = this.selection[0];
		if (!w) return;
		const others = pages.filter((p) => p !== w.page);
		if (!others.length) return;
		const made = await this.edit({ kind: 'duplicateOnPages', page: w.page, id: w.id, pages: others });
		if (made?.length) this.selected = [widgetKey(w), ...made];
	}

	/** Copies of the selected widget in a grid on its page: `columns` across and `rows`
	 * down, `gapX`, `gapY` points apart. Each is a field of its own, but a radio button's
	 * copies are buttons of its group. */
	async copies(rows: number, columns: number, gapX: number, gapY: number): Promise<void> {
		const w = this.selection[0];
		if (!w) return;
		const fields = gridBoxes(w.rect as Box, rows, columns, gapX, gapY).map(({ box }) => this.copyOf(w, w.page, box, true));
		if (fields.length) {
			const made = await this.add(fields);
			if (made) this.selected = [widgetKey(w), ...made];
		}
	}

	/** A field to make as a copy of `w` on `page` at `box`. */
	private copyOf(w: DesignWidget, page: number, box: Box, sameDoc: boolean): NewFieldInput {
		return {
			page,
			kind: newKindOf(w),
			rect: box,
			name: w.name,
			join: w.kind === 'radio' && sameDoc ? { page: w.page, id: w.id } : null,
			props: w.props
		};
	}

	/** Ctrl+C: the selected widgets on the system clipboard, for pasting into any document,
	 * in any window or another Lectrix; whether they got there. */
	async copy(): Promise<boolean> {
		const widgets = this.selection;
		if (!widgets.length) return false;
		const { data, names } = copyFields(this.tab.id, widgets);
		try {
			await copyFormFields(data, names);
			return true;
		} catch (e) {
			app.showError(toAppError(e));
			return false;
		}
	}

	/** Ctrl+X: copied, then deleted. */
	async cut(): Promise<void> {
		if (await this.copy()) await this.remove();
	}

	/** Ctrl+V: the fields on the clipboard on `page` (the one in view), each where it was (a
	 * little lower and to the right on the page they were copied from), selected. A radio
	 * button pasted into its document joins its group if the group is still there. */
	async paste(page = this.tab.currentPage): Promise<void> {
		let copied;
		try {
			copied = pastedFields(await pasteFormFields());
		} catch (e) {
			app.showError(toAppError(e));
			return;
		}
		if (!copied) {
			notifyNoFieldsToPaste();
			return;
		}
		const size = this.tab.pages[page];
		if (!size || this.tab.prepare !== this) return;
		const sameDoc = copied.doc === this.tab.id;
		const offset = sameDoc && page === copied.page ? PASTE_OFFSET : 0;
		const fields = copied.widgets.map((w) => {
			const r = w.rect;
			const box = clamp([r[0] + offset, r[1] + offset, r[2] + offset, r[3] + offset], size.width, size.height);
			const joinable =
				sameDoc &&
				w.kind === 'radio' &&
				this.widgets.some((g) => g.page === w.page && g.id === w.id && g.kind === 'radio' && g.name === w.name);
			return this.copyOf(w, page, box, joinable);
		});
		await this.add(fields);
	}

	/** Moves the selected widgets by (dx, dy) points, each kept on its page. */
	async nudge(dx: number, dy: number): Promise<void> {
		const rects = this.selection.map((w) => {
			const size = this.tab.pages[w.page];
			const b = this.boxOf(w);
			const box: Box = [b[0] + dx, b[1] + dy, b[2] + dx, b[3] + dy];
			return { w, box: size ? clamp(box, size.width, size.height) : box };
		});
		await this.setRects(rects, 'move');
	}

	/** The selected widgets given new boxes, worked out from theirs by `f`, page by page
	 * (aligning and spacing fields on different pages would mean nothing). */
	async arrange(f: (boxes: Box[], page: number) => Box[], change: RectChange): Promise<void> {
		const pages = new Map<number, DesignWidget[]>();
		for (const w of this.selection) pages.set(w.page, [...(pages.get(w.page) ?? []), w]);
		const rects: { w: DesignWidget; box: Box }[] = [];
		for (const [page, widgets] of pages) {
			const boxes = f(
				widgets.map((w) => this.boxOf(w)),
				page
			);
			widgets.forEach((w, i) => rects.push({ w, box: boxes[i]! }));
		}
		await this.setRects(rects, change);
	}

	/** How Tab goes through the fields of every page. */
	setTabOrder(order: TabOrder): Promise<string[] | null> {
		return this.edit({ kind: 'setTabOrder', order });
	}

	/** The page's tab order now, as the first page with fields has it ("rows" with none). */
	get tabOrder(): TabOrder {
		const orders = this.design?.tabOrders ?? [];
		const pages = new Set(this.widgets.map((w) => w.page));
		return orders.find((o) => pages.has(o.page))?.order ?? orders[0]?.order ?? 'rows';
	}

	/** Moves a widget one place earlier (-1) or later (1) in its page's Tab order, which
	 * makes the order manual. */
	async reorder(w: DesignWidget, step: -1 | 1): Promise<void> {
		const ids = this.onPage(w.page).map((g) => g.id);
		const i = ids.indexOf(w.id);
		const j = i + step;
		if (i < 0 || j < 0 || j >= ids.length) return;
		[ids[i], ids[j]] = [ids[j]!, ids[i]!];
		await this.edit({ kind: 'setPageOrder', page: w.page, ids });
	}

	/** Moves a field one place earlier (-1) or later (1) in the calculation order. */
	async reorderCalc(w: DesignWidget, step: -1 | 1): Promise<void> {
		const fields = this.calcOrder.map((g) => g.field);
		const i = fields.indexOf(w.field);
		const j = i + step;
		if (i < 0 || j < 0 || j >= fields.length) return;
		[fields[i], fields[j]] = [fields[j]!, fields[i]!];
		await this.edit({ kind: 'setCalculationOrder', fields });
	}

	/** Puts a field at place `to` in the calculation order. */
	async moveInCalcOrder(w: DesignWidget, to: number): Promise<void> {
		const fields = this.calcOrder.map((g) => g.field).filter((f) => f !== w.field);
		fields.splice(Math.max(0, Math.min(to, fields.length)), 0, w.field);
		await this.edit({ kind: 'setCalculationOrder', fields });
	}

	/** Puts a widget at place `to` in its page's Tab order. */
	async moveInOrder(w: DesignWidget, to: number): Promise<void> {
		const ids = this.onPage(w.page)
			.map((g) => g.id)
			.filter((id) => id !== w.id);
		ids.splice(Math.max(0, Math.min(to, ids.length)), 0, w.id);
		await this.edit({ kind: 'setPageOrder', page: w.page, ids });
	}
}
