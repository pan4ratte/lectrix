// The Combine view's state (section 6.4): the files added, the pages of the result in
// order, the options, and the merge in progress. Files are opened in Rust as sources (not
// tabs) so their thumbnails render; nothing is written until the user combines, and then
// only to a new file.

import {
	cancelMerge,
	closeDocument,
	executeMerge,
	openMergeSources,
	planMerge,
	stopReading,
	toAppError,
	type AppError,
	type BookLayout,
	type BookmarkMode,
	type CreateKind,
	type CreateSource,
	type LabelMode,
	type MergeProgress,
	type MergeRequest,
	type OpenResult,
	type PageSize
} from '#lib/ipc/index.ts';
import { GridSelection } from '#lib/components/gridselection.svelte.ts';
import { GridZoom } from '#lib/components/gridzoom.svelte.ts';
import type { DialogRequest, Toast } from '#lib/stores/app.svelte.ts';

import { FilesReading } from './reading.svelte.ts';

import {
	History,
	gatherPages,
	moveItems,
	movePages,
	nudgePages,
	pagesByFile,
	removePages,
	reportDetail,
	rotatePages,
	signedWarning,
	summary,
	type CombinePage
} from './pages.ts';

/** Distinct colors that tell files apart in the Combine view (`--lectrix-source-N` tokens). */
export const SOURCE_COLORS = 6;

export interface CombineSource {
	/** The source document's id in Rust. */
	id: number;
	name: string;
	path: string;
	pages: PageSize[];
	/** One label per page, or null without labels. */
	labels: string[] | null;
	revision: number;
	/** Holds a signature, which will not be valid in the combined file. */
	signed: boolean;
	/** Which `--lectrix-source-N` color marks its pages (1-based). */
	color: number;
	/** What it was made into a PDF from (the Create view, section 6.16); `pdf` for a PDF. */
	kind: CreateKind;
	/** How an e-book's pages are laid out. */
	book: BookLayout | null;
}

/** What the Combine view needs from the rest of the app. */
export interface CombineHost {
	notify(toast: Omit<Toast, 'id'>, timeoutMs?: number): void;
	showError(error: AppError): void;
	ask(request: Omit<DialogRequest, 'resolve'>): Promise<string>;
	askPassword(token: number, name: string, retry: boolean): void;
	/** Saves the document in tab `id`; false if that failed or was cancelled. */
	saveTab(id: number): Promise<boolean>;
	/** Shows the combined file (its tab). */
	opened(result: OpenResult): void;
	/** Whether a new size of the pictures is glided to (Settings' smooth zooming). */
	smoothZoom(): boolean;
}

export interface Snapshot {
	pages: CombinePage[];
	selected: number[];
	/** The files' ids, as they are listed. */
	order: number[];
}

/** The files selected in the list, by their ids. */
class FileSelection extends GridSelection {
	constructor(private readonly ids: () => number[]) {
		super();
	}

	protected keys(): number[] {
		return this.ids();
	}

	/** Files were made again under other ids. */
	rename(to: (id: number) => number) {
		this.selected = this.selected.map(to);
		if (this.focusKey !== null) this.focusKey = to(this.focusKey);
		if (this.anchor !== null) this.anchor = to(this.anchor);
	}
}

export class CombineState extends GridSelection {
	sources = $state<CombineSource[]>([]);
	/** Which files are selected, apart from the pages. */
	readonly files = new FileSelection(() => this.sources.map((s) => s.id));
	/** Files being read as they are added: how far, once it takes a moment. */
	readonly reading = new FilesReading(() => void stopReading().catch(() => {}));
	/** The view has closed: files that arrive now are closed again. */
	protected disposed = false;
	pages = $state<CombinePage[]>([]);
	bookmarks = $state<BookmarkMode>('nest');
	labels = $state<LabelMode>('keep');
	/** Set while combining, once the file name has been chosen. */
	progress = $state<MergeProgress | null>(null);
	running = $state(false);
	stopping = $state(false);
	/** Set once a merge succeeded and nothing changed since. */
	combinedAs = $state<string | null>(null);

	protected history = new History<Snapshot>();
	/** Bumped on every change, so undo availability is reactive. */
	protected version = $state(0);
	private nextKey = 1;
	private colorCount = 0;
	/** The size of the pictures (the toolbar's buttons, the keys, the wheel, a pinch). */
	readonly zoom: GridZoom;

	canUndo = $derived.by(() => {
		void this.version;
		return this.history.canUndo;
	});
	canRedo = $derived.by(() => {
		void this.version;
		return this.history.canRedo;
	});
	/** Files with pages in the list, in the order they are listed. */
	usedSources = $derived.by(() => {
		const used = new Set(this.pages.map((p) => p.source));
		return this.sources.filter((s) => used.has(s.id));
	});
	summary = $derived(summary(this.pages.length, this.usedSources.length));

	/** What a notification says when files are added while the view is busy. */
	protected busyMessage = 'Lectrix is combining files.';

	constructor(protected readonly host: CombineHost) {
		super();
		this.zoom = new GridZoom(() => host.smoothZoom());
	}

	protected keys(): number[] {
		return this.pages.map((p) => p.key);
	}

	source(id: number): CombineSource | undefined {
		return this.sources.find((s) => s.id === id);
	}

	/** Pages of `source` in the list now. */
	pagesFrom(source: number): number {
		return this.pages.filter((p) => p.source === source).length;
	}

	// ----- adding files -----

	/** Adds files the Open dialog asks for (PDFs, pictures and e-books, these made into
	 * PDFs as Rust adds them), or the recent file at index `recent`. */
	async addFiles(recent: number | null = null) {
		if (this.refuseBusy()) return;
		await this.read((onProgress) => openMergeSources(recent, onProgress));
	}

	protected async read(open: (onProgress: (p: MergeProgress) => void) => Promise<CreateSource[]>) {
		let reading = true;
		try {
			const added = await open((p) => {
				if (reading) this.reading.report(p);
			}).finally(() => (reading = false));
			this.addCreated(added);
		} catch (e) {
			this.reading.end();
			this.host.showError(toAppError(e));
		}
	}

	/** Adds files Rust opened for the view (from the dialog or a drop), unless the user
	 * stopped it. */
	addCreated(added: CreateSource[]) {
		if (this.reading.end() || this.disposed) {
			for (const a of added) if (a.result.kind === 'opened') void closeDocument(a.result.document.id).catch(() => {});
			return;
		}
		this.addOpened(
			added.map((a) => a.result),
			added
		);
	}

	/** Whether pictures or e-books are among the files (made into pages as Create PDF's
	 * options were not asked for). */
	get hasConverted(): boolean {
		return this.sources.some((s) => s.kind !== 'pdf');
	}

	/** True, after saying so, while files can't be added. */
	protected refuseBusy(): boolean {
		if (!this.running) return false;
		this.host.notify({ kind: 'info', message: this.busyMessage, suggestion: 'Stop it first, or wait for it to finish.' });
		return true;
	}

	/** Adds files opened as sources (from the dialog, a drop, or a password prompt);
	 * `made` says what each was made from, by place, if not all are PDFs. */
	addOpened(results: OpenResult[], made: readonly { kind: CreateKind; book: BookLayout | null }[] = []) {
		const added: CombinePage[] = [];
		for (const [i, result] of results.entries()) {
			switch (result.kind) {
				case 'opened': {
					const doc = result.document;
					if (!doc.flags.canCopy) {
						this.host.notify(
							{
								kind: 'error',
								message: `${doc.name} doesn’t allow copying its pages into another document.`,
								suggestion: 'Its security settings forbid it. Unlock it first (File > Unlock…), then add the unlocked file.'
							},
							12000
						);
						void closeDocument(doc.id).catch(() => {});
						break;
					}
					this.sources = [
						...this.sources,
						{
							id: doc.id,
							name: doc.name,
							path: doc.path,
							pages: doc.pages,
							labels: doc.labels,
							revision: doc.state.revision,
							signed: doc.flags.signed,
							color: (this.colorCount++ % SOURCE_COLORS) + 1,
							kind: made[i]?.kind ?? 'pdf',
							book: made[i]?.book ?? null
						}
					];
					added.push(...this.newPages(doc.id, doc.pages.map((_, i) => i)));
					break;
				}
				case 'needsPassword':
					this.host.askPassword(result.token, result.name, result.retry);
					break;
				case 'failed':
					this.host.notify(
						{ kind: 'error', message: `${result.name}: ${result.error.message}`, suggestion: result.error.suggestion },
						12000
					);
					break;
				case 'alreadyOpen':
					// Sources are never matched to tabs, so this does not happen.
					break;
			}
		}
		if (added.length) {
			this.change({ pages: [...this.pages, ...added], selected: [] });
		}
	}

	protected newPages(source: number, pages: number[]): CombinePage[] {
		return pages.map((page) => ({ key: this.nextKey++, source, page, rotation: 0 }));
	}

	/** Puts the files' pages that are not in the list back, at the end, in their order. */
	restoreFiles(ids: readonly number[]) {
		const missing = ids.flatMap((id) => {
			const present = new Set(this.pages.filter((p) => p.source === id).map((p) => p.page));
			const pages = this.source(id)?.pages.map((_, i) => i) ?? [];
			return this.newPages(
				id,
				pages.filter((i) => !present.has(i))
			);
		});
		if (missing.length) this.change({ pages: [...this.pages, ...missing] });
	}

	/** Leaves the files out: takes their pages out of the list. */
	removeFiles(ids: readonly number[]) {
		this.remove(new Set(this.pages.filter((p) => ids.includes(p.source)).map((p) => p.key)));
	}

	/** The files' ids as listed once `ids` went into gap `gap` of the list as it is (0 is
	 * before the first file), together and in their order; null if that changes nothing. */
	orderWith(ids: readonly number[], gap: number): number[] | null {
		const from = this.sources.flatMap((s, i) => (ids.includes(s.id) ? [i] : []));
		const order = moveItems(this.sources, from, gap).map((s) => s.id);
		return order.every((id, i) => id === this.sources[i]?.id) ? null : order;
	}

	/**
	 * Puts files at another place in the list (`orderWith`). Their pages go with them: each
	 * file's come together before the pages of the file listed after it (`gatherPages`).
	 * One undo step.
	 */
	moveFiles(ids: readonly number[], gap: number) {
		const order = this.orderWith(ids, gap);
		if (!order) return;
		// From the last to the first, so each finds the pages of the one after it in place.
		const pages = order.filter((id) => ids.includes(id)).reduceRight((all, id) => gatherPages(all, order, id), this.pages);
		this.change({ pages, order });
	}

	/** Moves files one place up (`-1`) or down (`1`) the list, as a block. */
	nudgeFiles(ids: readonly number[], direction: 1 | -1) {
		const indexes = this.sources.flatMap((s, i) => (ids.includes(s.id) ? [i] : []));
		const first = indexes[0];
		const last = indexes[indexes.length - 1];
		if (first === undefined || last === undefined) return;
		if (direction < 0 ? first === 0 : last === this.sources.length - 1) return;
		this.moveFiles(ids, direction < 0 ? first - 1 : last + 2);
	}

	/** Lists the files the other way round; their pages go with them, each file's together
	 * in the order they have. */
	reverseFiles() {
		if (this.running || this.sources.length < 2) return;
		const order = this.sources.map((s) => s.id).reverse();
		this.change({ order, pages: pagesByFile(this.pages, order) });
	}

	// ----- editing the list (undoable) -----

	protected snapshot(): Snapshot {
		return { pages: this.pages, selected: this.selected, order: this.sources.map((s) => s.id) };
	}

	protected change(next: Partial<Snapshot>) {
		this.history.push(this.snapshot());
		if (next.pages) this.pages = next.pages;
		if (next.selected) this.selected = next.selected;
		if (next.order) this.listFiles(next.order);
		this.combinedAs = null;
		this.version++;
	}

	/** Lists the files in `order` (their ids); files it does not name, added since, stay
	 * after them as they are. */
	private listFiles(order: readonly number[]) {
		const place = new Map(order.map((id, i) => [id, i]));
		const at = (s: CombineSource) => place.get(s.id) ?? order.length;
		// (Sorting is stable, so files with the same place keep their order.)
		this.sources = [...this.sources].sort((a, b) => at(a) - at(b));
	}

	remove(keys: ReadonlySet<number>) {
		if (keys.size === 0) return;
		// Focus moves to the page after the removed ones, as in a file list.
		const index = this.pages.findIndex((p) => keys.has(p.key));
		const pages = removePages(this.pages, keys);
		this.change({ pages, selected: [] });
		const next = pages[Math.min(index, pages.length - 1)];
		this.focusKey = next?.key ?? null;
		if (next) this.selected = [next.key];
	}

	rotate(keys: ReadonlySet<number>, degrees: number) {
		if (keys.size === 0) return;
		this.change({ pages: rotatePages(this.pages, keys, degrees) });
	}

	move(keys: ReadonlySet<number>, gap: number) {
		const pages = movePages(this.pages, keys, gap);
		if (pages.every((p, i) => p === this.pages[i])) return;
		this.change({ pages });
	}

	nudge(direction: 1 | -1) {
		const pages = nudgePages(this.pages, this.selectedSet, direction);
		if (pages !== this.pages) this.change({ pages });
	}

	undo() {
		const previous = this.history.undo(this.snapshot());
		if (previous) this.restore(previous);
	}

	redo() {
		const next = this.history.redo(this.snapshot());
		if (next) this.restore(next);
	}

	private restore(snapshot: Snapshot) {
		this.pages = snapshot.pages;
		this.selected = snapshot.selected;
		this.listFiles(snapshot.order);
		this.combinedAs = null;
		this.version++;
	}

	// ----- combining -----

	async combine() {
		if (this.running || this.pages.length === 0) return;
		const used = this.usedSources.map((s) => s.id);
		const index = new Map(used.map((id, i) => [id, i]));
		const signed = this.usedSources.filter((s) => s.signed).map((s) => s.name);
		if (signed.length && (await this.host.ask(signedWarning(signed, false))) !== 'go') return;
		try {
			const plan = await planMerge(used);
			if (plan.missing.length) {
				const one = plan.missing.length === 1;
				this.host.notify(
					{
						kind: 'error',
						message: `${plan.missing.join(', ')} ${one ? 'was' : 'were'} moved or deleted.`,
						suggestion: `Remove ${one ? 'it' : 'them'} from the list, then add ${one ? 'it' : 'them'} again from the new place.`
					},
					12000
				);
				return;
			}
			if (plan.unsaved.length) {
				const one = plan.unsaved.length === 1;
				const choice = await this.host.ask({
					title: 'Unsaved changes',
					message: `${plan.unsaved.map((u) => u.name).join(', ')} ${one ? 'has' : 'have'} unsaved changes in ${one ? 'its tab' : 'their tabs'}.`,
					detail: 'Combining uses files as they are saved on disk.',
					buttons: [
						{ id: 'save', label: 'Save and combine', primary: true },
						{ id: 'saved', label: 'Use saved version' },
						{ id: 'cancel', label: 'Cancel' }
					],
					cancel: 'cancel'
				});
				if (choice === 'cancel') return;
				if (choice === 'save') {
					for (const unsaved of plan.unsaved) {
						if (!(await this.host.saveTab(unsaved.tab))) return;
					}
				}
			}
		} catch (e) {
			this.host.showError(toAppError(e));
			return;
		}

		const request: MergeRequest = {
			sources: used,
			pages: this.pages.map((p) => ({ source: index.get(p.source) ?? 0, page: p.page, rotation: p.rotation })),
			bookmarks: this.bookmarks,
			labels: this.labels
		};
		const done = this.summary;
		this.running = true;
		this.stopping = false;
		this.progress = null;
		try {
			const outcome = await executeMerge(request, (p) => {
				this.progress = p;
			});
			if (!outcome) return;
			this.combinedAs = outcome.name;
			this.host.opened(outcome.opened);
			const detail = reportDetail(outcome.report);
			this.host.notify(
				{ kind: 'info', message: `Combined ${done} into ${outcome.name}.`, suggestion: detail },
				detail ? 15000 : 8000
			);
		} catch (e) {
			const error = toAppError(e);
			if (error.code === 'cancelled') this.host.notify({ kind: 'info', message: error.message });
			else this.host.showError(error);
		} finally {
			this.running = false;
			this.stopping = false;
			this.progress = null;
		}
	}

	/** Stops the merge in progress; it ends without writing a file. */
	stop() {
		if (!this.running || this.stopping) return;
		this.stopping = true;
		void cancelMerge().catch(() => {});
	}

	/** Closes every source (when the Combine view closes). */
	async dispose() {
		this.disposed = true;
		this.zoom.stopZoom();
		const ids = this.sources.map((s) => s.id);
		this.sources = [];
		this.pages = [];
		await Promise.all(ids.map((id) => closeDocument(id).catch(() => {})));
	}
}
