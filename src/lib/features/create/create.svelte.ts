// The Create view's state (section 6.16): the Combine view's (files, pages in order,
// undo), with pictures and PDFs as files, the pictures' options, and creating new
// documents that open unsaved instead of a file written through Save As. Pictures are made
// into PDFs in Rust as they are added, and again when the options of their pages change.

import {
	closeDocument,
	convertCreateSources,
	createSettings,
	executeCreate,
	openCreateDropped,
	openCreateSources,
	planMerge,
	setCreateSettings,
	toAppError,
	type CreateRequest,
	type CreateSettings,
	type CreateSource
} from '#lib/ipc/index.ts';
import { CombineState, type CombineHost, type CombineSource, type Snapshot } from '#lib/features/merge/combine.svelte.ts';
import { reportDetail, signedWarning, type CombinePage } from '#lib/features/merge/pages.ts';
import type { OpenResult } from '#lib/ipc/index.ts';

import { defaultSettings } from './options.ts';

/** What the Create view needs besides what the Combine view does. */
export interface CreateHost extends CombineHost {
	/** Shows the new documents (their tabs). */
	openedAll(results: OpenResult[]): void;
}

export class CreateState extends CombineState {
	settings = $state<CreateSettings>(defaultSettings(typeof navigator === 'undefined' ? 'en-US' : navigator.language));
	/** Pictures are being made again with new options. */
	converting = $state(false);

	private convertAgain = false;
	private disposed = false;
	protected override busyMessage = 'Lectrix is making a PDF.';

	constructor(private readonly createHost: CreateHost) {
		super(createHost);
		void createSettings()
			.then((stored) => {
				if (stored) this.settings = stored;
			})
			.catch(() => {});
	}

	/** Whether any file listed is a picture (the pictures' options matter). */
	get hasPictures(): boolean {
		return this.sources.some((s) => s.picture);
	}

	// ----- adding files -----

	/** Adds files the Open dialog asks for (PDFs and pictures), or the recent file at
	 * index `recent`. */
	override async addFiles(recent: number | null = null) {
		if (this.refuseBusy()) return;
		try {
			this.addCreated(await openCreateSources(recent));
		} catch (e) {
			this.host.showError(toAppError(e));
		}
	}

	/** Adds the pictures dropped where they couldn't go (kept in Rust under `token`). */
	async addDropped(token: number) {
		if (this.refuseBusy()) return;
		try {
			this.addCreated(await openCreateDropped(token));
		} catch (e) {
			this.host.showError(toAppError(e));
		}
	}

	/** Adds files Rust opened for the Create view (from the dialog or a drop). */
	addCreated(added: CreateSource[]) {
		if (this.disposed) {
			for (const a of added) if (a.result.kind === 'opened') void closeDocument(a.result.document.id).catch(() => {});
			return;
		}
		this.addOpened(
			added.map((a) => a.result),
			added.map((a) => a.picture)
		);
	}

	// ----- options -----

	/** Changes the options; pictures are made again when their pages change size. */
	setSettings(next: Partial<CreateSettings>) {
		const before = this.settings;
		this.settings = { ...before, ...next };
		void setCreateSettings(this.settings).catch(() => {});
		this.combinedAs = null;
		const pagesChange =
			before.pageSize !== this.settings.pageSize ||
			(this.settings.pageSize === 'paper' &&
				(before.paper !== this.settings.paper ||
					before.margin !== this.settings.margin ||
					(this.settings.paper === 'custom' &&
						(before.customWidth !== this.settings.customWidth || before.customHeight !== this.settings.customHeight))));
		if (pagesChange) void this.convertPictures();
	}

	/** Makes the pictures listed again with the options now (one at a time: a change made
	 * meanwhile runs once this one is done). */
	private async convertPictures() {
		if (this.converting) {
			this.convertAgain = true;
			return;
		}
		this.converting = true;
		try {
			do {
				this.convertAgain = false;
				const ids = this.sources.filter((s) => s.picture).map((s) => s.id);
				if (ids.length === 0) break;
				// (Rust makes them with the options it was last sent.)
				await setCreateSettings(this.settings);
				const made = await convertCreateSources(ids);
				if (this.disposed) {
					for (const m of made) if (m.result.kind === 'opened') void closeDocument(m.result.document.id).catch(() => {});
					return;
				}
				this.replaceConverted(ids, made);
			} while (this.convertAgain);
		} catch (e) {
			this.host.showError(toAppError(e));
		} finally {
			this.converting = false;
		}
	}

	/** Puts the pictures made again in place of the old ones: their pages keep their
	 * places, turns and selection, also in the undo history. */
	private replaceConverted(ids: number[], made: CreateSource[]) {
		const renamed = new Map<number, CombineSource>();
		const failed: string[] = [];
		let suggestion: string | null = null;
		ids.forEach((id, i) => {
			const result = made[i]?.result;
			const source = this.source(id);
			if (!result) return;
			if (result.kind === 'opened') {
				const doc = result.document;
				if (!source) {
					void closeDocument(doc.id).catch(() => {});
					return;
				}
				renamed.set(id, {
					...source,
					id: doc.id,
					pages: doc.pages,
					labels: doc.labels,
					revision: doc.state.revision
				});
			} else if (result.kind === 'failed') {
				failed.push(result.name);
				suggestion = result.error.suggestion ?? null;
			}
		});
		if (renamed.size) {
			const mapPages = (pages: CombinePage[]) =>
				pages
					.map((p) => {
						const to = renamed.get(p.source);
						return to ? { ...p, source: to.id } : p;
					})
					// (A picture changed on disk may have fewer pages now.)
					.filter((p) => {
						const source = [...renamed.values()].find((s) => s.id === p.source);
						return !source || p.page < source.pages.length;
					});
			const mapOrder = (order: number[]) => order.map((id) => renamed.get(id)?.id ?? id);
			this.sources = this.sources.map((s) => renamed.get(s.id) ?? s);
			this.pages = mapPages(this.pages);
			this.history.map((s: Snapshot) => ({ ...s, pages: mapPages(s.pages), order: mapOrder(s.order) }));
			this.version++;
		}
		if (failed.length) {
			this.host.notify(
				{
					kind: 'error',
					message: `${failed.join(', ')} couldn’t be made again with the new options.`,
					suggestion
				},
				12000
			);
		}
	}

	// ----- creating -----

	/** Makes the new documents and opens them, unsaved. */
	async create() {
		if (this.running || this.converting || this.pages.length === 0) return;
		const used = this.usedSources.map((s) => s.id);
		const index = new Map(used.map((id, i) => [id, i]));
		const signed = this.usedSources.filter((s) => s.signed).map((s) => s.name);
		if (signed.length && (await this.host.ask(signedWarning(signed, false, true))) !== 'go') return;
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
					detail: 'Creating uses files as they are saved on disk.',
					buttons: [
						{ id: 'save', label: 'Save and create', primary: true },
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

		const request: CreateRequest = {
			sources: used,
			pages: this.pages.map((p) => ({ source: index.get(p.source) ?? 0, page: p.page, rotation: p.rotation })),
			bookmarks: this.bookmarks,
			labels: this.labels,
			quality: this.settings.quality,
			perFile: this.settings.perFile
		};
		this.running = true;
		this.stopping = false;
		this.progress = null;
		try {
			const outcome = await executeCreate(request, (p) => {
				this.progress = p;
			});
			const one = outcome.names.length === 1;
			this.combinedAs = one ? (outcome.names[0] ?? '') : `${outcome.names.length.toLocaleString()} PDFs`;
			this.createHost.openedAll(outcome.opened);
			const detail = reportDetail(outcome.report);
			const pages = outcome.report.pages;
			const message = one
				? `Created a PDF of ${pages.toLocaleString()} ${pages === 1 ? 'page' : 'pages'}.`
				: `Created ${outcome.names.length.toLocaleString()} PDFs.`;
			const keep = one ? 'It is not saved yet: save it to keep it.' : 'They are not saved yet: save them to keep them.';
			this.host.notify({ kind: 'info', message, suggestion: detail ? `${keep} ${detail}` : keep }, detail ? 15000 : 8000);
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

	override async dispose() {
		this.disposed = true;
		await super.dispose();
	}
}
