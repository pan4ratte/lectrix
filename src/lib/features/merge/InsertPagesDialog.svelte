<script lang="ts">
	// "Insert pages from file" (section 6.4): which pages of the chosen file (of several
	// files, all their pages, in the files' order), how pictures and e-books among them are made
	// into pages (section 6.16's options, for pictures with the paper of the page they go after
	// first), and what happens to the PDFs' and e-books' bookmarks and page labels. Where they go is decided before it
	// opens, in the grid of pages (section 6.7), and it says where. One undoable step for
	// each PDF, or for everything with pictures or e-books among the files.
	import { Dialog } from 'bits-ui';
	import { untrack } from 'svelte';

	import Dropdown from '#lib/components/Dropdown.svelte';
	import { held } from '#lib/components/held.svelte.ts';
	import ProgressBar from '#lib/components/ProgressBar.svelte';
	import BookOptions from '#lib/features/create/BookOptions.svelte';
	import { bookmarkedKinds, layoutOf, sameLayout } from '#lib/features/create/books.ts';
	import PictureOptions from '#lib/features/create/PictureOptions.svelte';
	import { PAPERS, defaultSettings, pagePaperLabel } from '#lib/features/create/options.ts';
	import { insertPlace } from '#lib/features/organize/pages.ts';
	import { parsePageRanges } from '#lib/features/viewer/ranges.ts';
	import { pageName } from '#lib/features/viewer/pagebox.ts';
	import {
		cancelMerge,
		insertPictureSettings,
		type BookmarkMode,
		type CreatePaper,
		type CreateSettings,
		type InsertLabelMode
	} from '#lib/ipc/index.ts';
	import { app, type InsertFile } from '#lib/stores/app.svelte.ts';

	/** The insertion asked about: the last one, which the dialog goes on showing while it
	 * closes. `app.insertRequest` is the one that can still be answered. */
	// (Replace pages asks in a dialog of its own.)
	const last = held(() => (app.insertRequest?.replace ? null : app.insertRequest));
	const request = $derived(last.current);
	const tab = $derived(request ? (app.tabs.find((t) => t.id === request.tabId) ?? null) : null);
	/** The file, when one came alone: its pages can be picked. */
	const alone = $derived(request?.sources.length === 1 ? request.sources[0]! : null);
	const hasPictures = $derived(request?.sources.some((s) => s.kind === 'picture') ?? false);
	const hasBooks = $derived(request?.sources.some((s) => s.kind === 'ebook') ?? false);
	/** Some files are made into pages as the options say. */
	const converted = $derived(hasPictures || hasBooks);
	/** How many PDFs and e-books there are: bookmarks and page labels are theirs. */
	const bookmarked = $derived(request?.sources.filter((s) => s.kind !== 'picture').length ?? 0);
	const pdfs = $derived(request?.sources.filter((s) => s.kind === 'pdf').length ?? 0);
	/** What they are called; "file" when there is nothing else. */
	const what = $derived(hasPictures ? bookmarkedKinds(request?.sources.map((s) => s.kind) ?? []) : 'file');

	const locale = typeof navigator === 'undefined' ? 'en-US' : navigator.language;
	/** How the pictures' and e-books' pages are made: as the last time. */
	let settings = $state<CreateSettings>(defaultSettings(locale));
	/** The paper pictures are fitted on: `page` is that of the page they go after (the first
	 * page, before it), which every insertion starts with. */
	let paper = $state<CreatePaper | 'page'>('page');
	let badSize = $state(false);
	let badBookSize = $state(false);
	const besidePage = $derived(request ? Math.max(0, request.at - 1) : 0);
	const besideSize = $derived(tab?.pages[besidePage] ?? null);
	const papers = $derived<{ value: CreatePaper | 'page'; label: string }[]>([
		...(tab && besideSize
			? [
					{
						value: 'page' as const,
						label: pagePaperLabel(pageName(besidePage, tab.displayLabels), besideSize.width, besideSize.height, locale)
					}
				]
			: []),
		...PAPERS
	]);

	let which = $state<'all' | 'range'>('all');
	let rangeText = $state('');
	let bookmarks = $state<BookmarkMode>('nest');
	let labels = $state<InsertLabelMode>('keep');
	let error = $state('');
	let busy = $state(false);

	// A new file: start from its suggested position.
	$effect(() => {
		const current = request;
		if (!current) return;
		untrack(() => {
			which = 'all';
			rangeText = '';
			error = '';
			busy = false;
			stopping = false;
			paper = 'page';
			if (!converted) return;
			void insertPictureSettings()
				.then((stored) => {
					if (stored && request === current) settings = stored;
				})
				.catch(() => {});
		});
	});

	/** The pictures' and e-books' pages are being made: how far. */
	const progress = $derived(busy ? app.insertProgress : null);
	let stopping = $state(false);

	function stop() {
		stopping = true;
		void cancelMerge().catch(() => {});
	}

	/** How many pages `source` has: an e-book that is to be laid out anew has others. */
	function countText(source: InsertFile): string {
		if (source.book && !sameLayout(source.book, layoutOf(settings))) return 'E-book';
		return source.pages.length === 1 ? '1 page' : `${source.pages.length.toLocaleString()} pages`;
	}

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		if (!app.insertRequest || app.insertRequest.replace || !request || !tab || busy || (hasPictures && badSize) || (hasBooks && badBookSize)) return;
		let pages: number[] = [];
		if (alone && which === 'range') {
			const count = alone.pages.length;
			const parsed = parsePageRanges(rangeText, count);
			if (!parsed?.length) {
				error = `Enter pages between 1 and ${count}, for example 1-3, 7.`;
				return;
			}
			pages = parsed;
		}
		error = '';
		busy = true;
		stopping = false;
		const pagePaper: [number, number] | null = paper === 'page' && besideSize ? [besideSize.width, besideSize.height] : null;
		await app.insertPages(pages, bookmarks, labels, converted ? { settings: $state.snapshot(settings), pagePaper } : null);
		busy = false;
	}
</script>

<Dialog.Root
	open={app.insertRequest !== null && !app.insertRequest.replace}
	onOpenChange={(open) => {
		if (!open && !busy) app.cancelInsert();
	}}
>
	<Dialog.Portal>
		<Dialog.Overlay class="dialog-overlay" />
		<Dialog.Content class="dialog-content max-h-[calc(100vh-32px)] w-[440px] overflow-x-hidden overflow-y-auto">
			{#if request && tab}
				<Dialog.Title class="truncate text-base font-semibold">
					Insert pages from {alone ? alone.name : `${request.sources.length} files`}
				</Dialog.Title>
				<Dialog.Description class="mt-1 text-sm text-fg-muted">
					Into {tab.name}, {insertPlace(request.at, tab.pageCount, tab.displayLabels)}.
					{#if hasPictures}Each picture becomes a page.{/if}
					{#if hasBooks}{alone ? 'The e-book is' : 'E-books are'} laid out on pages, with {alone ? 'its' : 'their'} links.{/if}
					{#if pdfs > 0}{converted ? 'Pages of PDFs' : 'Inserted pages'} keep their annotations, links and form fields.{/if}
				</Dialog.Description>
				<form class="mt-4 flex flex-col gap-4" onsubmit={submit}>
					{#if !alone}
						<fieldset class="flex flex-col gap-2">
							<legend class="mb-1 text-sm font-medium">Files</legend>
							<ol class="flex max-h-[132px] flex-col gap-1 overflow-y-auto overflow-x-hidden text-sm" aria-label="Files to insert">
								{#each request.sources as source (source.id)}
									<li class="flex items-baseline justify-between gap-3">
										<span class="truncate">{source.name}</span>
										<span class="shrink-0 text-fg-muted tabular-nums">{countText(source)}</span>
									</li>
								{/each}
							</ol>
							<p class="text-sm text-fg-muted">
								Every page of each file, in this order. {converted
									? 'Undo takes them all back at once.'
									: 'Undo takes them back a file at a time.'}
							</p>
						</fieldset>
					{:else if alone.kind === 'pdf' || (alone.kind === 'picture' && alone.pages.length > 1)}
						<!-- (A picture is one page, but for a TIFF of several. Which pages an e-book has
						     depends on the options below.) -->
						<fieldset class="flex flex-col gap-2">
							<legend class="mb-1 text-sm font-medium">Pages</legend>
							<label class="flex items-center gap-2">
								<input type="radio" bind:group={which} value="all" />
								All {alone.pages.length.toLocaleString()}
								{alone.pages.length === 1 ? 'page' : 'pages'}
							</label>
							<label class="flex items-center gap-2">
								<input type="radio" bind:group={which} value="range" />
								Pages
								<input
									class="field h-7 flex-1"
									bind:value={rangeText}
									onfocus={() => (which = 'range')}
									placeholder="1-3, 7"
									aria-label="Pages to insert"
								/>
							</label>
						</fieldset>
					{/if}
					{#if hasPictures}
						<fieldset class="flex flex-col gap-2" disabled={busy}>
							<legend class="mb-1 text-sm font-medium">Picture pages</legend>
							<PictureOptions
								{settings}
								{paper}
								{papers}
								bind:badSize
								onchange={(next) => (settings = { ...settings, ...next })}
								onpaper={(picked) => {
									paper = picked;
									if (picked !== 'page') settings = { ...settings, paper: picked };
								}}
							/>
						</fieldset>
					{/if}
					{#if hasBooks}
						<fieldset class="flex flex-col gap-2" disabled={busy} data-book-options>
							<legend class="mb-1 text-sm font-medium">E-book pages</legend>
							<BookOptions {settings} bind:badSize={badBookSize} onchange={(next) => (settings = { ...settings, ...next })} />
						</fieldset>
					{/if}
					{#if bookmarked > 0}
						<fieldset class="flex flex-col gap-2">
							<legend class="mb-1 text-sm font-medium">Bookmarks</legend>
							<Dropdown
								class="h-7 w-full"
								bind:value={bookmarks}
								label={bookmarked === 1 ? 'Bookmarks of the inserted file' : 'Bookmarks of the inserted files'}
								options={[
									{
										value: 'nest',
										label:
											bookmarked === 1
												? `One bookmark for the ${what}, with its bookmarks inside`
												: `One bookmark for each ${what}, with its bookmarks inside`
									},
									{
										value: 'flat',
										label: bookmarked === 1 ? `The ${what}’s bookmarks as they are` : `Each ${what}’s bookmarks as they are`
									},
									{ value: 'drop', label: 'No bookmarks' }
								]}
							/>
						</fieldset>
						<fieldset class="flex flex-col gap-2">
							<legend class="mb-1 text-sm font-medium">Page labels</legend>
							<label class="flex items-center gap-2">
								<input type="radio" bind:group={labels} value="keep" />
								The inserted pages keep their labels
							</label>
							<label class="flex items-center gap-2">
								<input type="radio" bind:group={labels} value="follow" />
								Number them with the pages around them
							</label>
						</fieldset>
					{/if}
					{#if error}
						<p class="text-sm text-danger" role="alert">{error}</p>
					{/if}
					{#if progress}
						<div class="flex flex-col gap-2">
							<p class="text-sm text-fg-muted" aria-live="polite">
								{stopping
									? 'Stopping…'
									: progress.total === 1
										? 'Making the pages…'
										: `Making the pages: ${Math.min(progress.done + 1, progress.total).toLocaleString()} of ${progress.total.toLocaleString()}`}
							</p>
							<ProgressBar label="Making the pages: progress" value={progress.done + progress.part} max={progress.total} />
						</div>
					{/if}
					<div class="flex justify-end gap-2">
						{#if progress}
							<button type="button" class="button" disabled={stopping} onclick={stop}>Stop</button>
						{:else}
							<button type="button" class="button" disabled={busy} onclick={() => app.cancelInsert()}>Cancel</button>
						{/if}
						<button type="submit" class="button button-primary" disabled={busy}>
							{busy ? 'Inserting…' : 'Insert'}
						</button>
					</div>
				</form>
			{/if}
		</Dialog.Content>
	</Dialog.Portal>
</Dialog.Root>
