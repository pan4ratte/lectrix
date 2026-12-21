<script lang="ts">
	// "Insert pages from file" (section 6.4): which pages of the chosen file (of several
	// files, all their pages, in the files' order), how pictures among them are made into
	// pages (section 6.16's options, with the paper of the page they go after first), and
	// what happens to the PDFs' bookmarks and page labels. Where they go is decided before it
	// opens, in the grid of pages (section 6.7), and it says where. One undoable step for
	// each PDF, or for everything with pictures among the files.
	import { Dialog } from 'bits-ui';
	import { untrack } from 'svelte';

	import Dropdown from '#lib/components/Dropdown.svelte';
	import { held } from '#lib/components/held.svelte.ts';
	import ProgressBar from '#lib/components/ProgressBar.svelte';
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
	import { app } from '#lib/stores/app.svelte.ts';

	/** The insertion asked about: the last one, which the dialog goes on showing while it
	 * closes. `app.insertRequest` is the one that can still be answered. */
	const last = held(() => app.insertRequest);
	const request = $derived(last.current);
	const tab = $derived(request ? (app.tabs.find((t) => t.id === request.tabId) ?? null) : null);
	/** The file, when one came alone: its pages can be picked. */
	const alone = $derived(request?.sources.length === 1 ? request.sources[0]! : null);
	const hasPictures = $derived(request?.sources.some((s) => s.picture) ?? false);
	/** How many PDFs there are: bookmarks and page labels are theirs. */
	const pdfs = $derived(request?.sources.filter((s) => !s.picture).length ?? 0);

	const locale = typeof navigator === 'undefined' ? 'en-US' : navigator.language;
	/** How the pictures' pages are made: as the last time. */
	let settings = $state<CreateSettings>(defaultSettings(locale));
	/** The paper they are fitted on: `page` is that of the page they go after (the first
	 * page, before it), which every insertion starts with. */
	let paper = $state<CreatePaper | 'page'>('page');
	let badSize = $state(false);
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
			if (!hasPictures) return;
			void insertPictureSettings()
				.then((stored) => {
					if (stored && request === current) settings = stored;
				})
				.catch(() => {});
		});
	});

	/** The pictures' pages are being made: how far. */
	const progress = $derived(busy ? app.insertProgress : null);
	let stopping = $state(false);

	function stop() {
		stopping = true;
		void cancelMerge().catch(() => {});
	}

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		if (!app.insertRequest || !request || !tab || busy || (hasPictures && badSize)) return;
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
		await app.insertPages(pages, bookmarks, labels, hasPictures ? { settings: $state.snapshot(settings), pagePaper } : null);
		busy = false;
	}
</script>

<Dialog.Root
	open={app.insertRequest !== null}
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
					{#if pdfs > 0}{hasPictures ? 'Pages of PDFs' : 'Inserted pages'} keep their annotations, links and form fields.{/if}
				</Dialog.Description>
				<form class="mt-4 flex flex-col gap-4" onsubmit={submit}>
					{#if !alone}
						<fieldset class="flex flex-col gap-2">
							<legend class="mb-1 text-sm font-medium">Files</legend>
							<ol class="flex max-h-[132px] flex-col gap-1 overflow-y-auto overflow-x-hidden text-sm" aria-label="Files to insert">
								{#each request.sources as source (source.id)}
									<li class="flex items-baseline justify-between gap-3">
										<span class="truncate">{source.name}</span>
										<span class="shrink-0 text-fg-muted tabular-nums">
											{source.pages.length === 1 ? '1 page' : `${source.pages.length.toLocaleString()} pages`}
										</span>
									</li>
								{/each}
							</ol>
							<p class="text-sm text-fg-muted">
								Every page of each file, in this order. {hasPictures
									? 'Undo takes them all back at once.'
									: 'Undo takes them back a file at a time.'}
							</p>
						</fieldset>
					{:else if !alone.picture || alone.pages.length > 1}
						<!-- (A picture is one page, but for a TIFF of several.) -->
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
					{#if pdfs > 0}
						<fieldset class="flex flex-col gap-2">
							<legend class="mb-1 text-sm font-medium">Bookmarks</legend>
							<Dropdown
								class="h-7 w-full"
								bind:value={bookmarks}
								label={pdfs === 1 ? 'Bookmarks of the inserted file' : 'Bookmarks of the inserted files'}
								options={[
									{
										value: 'nest',
										label:
											pdfs === 1
												? `One bookmark for the ${hasPictures ? 'PDF' : 'file'}, with its bookmarks inside`
												: `One bookmark for each ${hasPictures ? 'PDF' : 'file'}, with its bookmarks inside`
									},
									{
										value: 'flat',
										label: `The ${hasPictures ? 'PDF' : 'file'}${pdfs === 1 ? '’s' : 's’'} bookmarks as they are`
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
									: `Making the pictures’ pages: ${Math.min(progress.done + 1, progress.total).toLocaleString()} of ${progress.total.toLocaleString()}`}
							</p>
							<ProgressBar label="Making the pictures’ pages: progress" value={progress.done} max={progress.total} />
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
