<script lang="ts">
	// The Create view (section 6.16): the files on the left with the options, in a pane that
	// resizes from its edge as the side panes do, every page of every file in one grid, and
	// the Create button. Files are PDFs, pictures and e-books; the last two are made into pages
	// as they are added. Pages can be reordered, turned and removed as in the Combine view; the
	// files are only read, and the new documents open unsaved.
	import { FilePlus, ImagePlus, Redo2, RotateCcw, RotateCw, Trash, Undo2, ZoomIn, ZoomOut } from '@lucide/svelte';

	import PaneResizer from '#lib/components/PaneResizer.svelte';
	import { CREATE_LIMITS, shownWidth } from '#lib/components/panes.ts';
	import type { BookmarkMode, LabelMode } from '#lib/ipc/index.ts';
	import CombineFiles from '#lib/features/merge/CombineFiles.svelte';
	import CombineGrid from '#lib/features/merge/CombineGrid.svelte';
	import CopyProgress from '#lib/features/merge/CopyProgress.svelte';
	import { app } from '#lib/stores/app.svelte.ts';

	import BookOptions from './BookOptions.svelte';
	import { bookmarkedKinds } from './books.ts';
	import type { CreateState } from './create.svelte.ts';
	import { PAPERS } from './options.ts';
	import PictureOptions from './PictureOptions.svelte';

	let { create }: { create: CreateState } = $props();

	const bookmarked = $derived(bookmarkedKinds(create.sources.map((s) => s.kind)));
	const bookmarkOptions = $derived<{ value: BookmarkMode; label: string }[]>([
		{ value: 'nest', label: `One bookmark per ${bookmarked}, with its bookmarks inside` },
		{ value: 'flat', label: `Each ${bookmarked}’s bookmarks as they are` },
		{ value: 'drop', label: 'No bookmarks' }
	]);
	const LABEL_OPTIONS: { value: LabelMode; label: string }[] = [
		{ value: 'keep', label: 'Each page keeps its label' },
		{ value: 'continuous', label: 'Number all pages 1, 2, 3…' },
		{ value: 'none', label: 'No page labels' }
	];

	const hasSelection = $derived(create.selected.length > 0);
	const settings = $derived(create.settings);
	const busy = $derived(create.running || create.converting);

	let windowWidth = $state(typeof window === 'undefined' ? 0 : window.innerWidth);
	const paneWidth = $derived(shownWidth(app.createWidth, CREATE_LIMITS, windowWidth));
</script>

<svelte:window bind:innerWidth={windowWidth} />

<div class="flex min-h-0 flex-1">
	<aside
		class="relative flex shrink-0 flex-col border-r border-line bg-chrome"
		style:width="{paneWidth}px"
		aria-label="Files and options"
		data-create-pane
	>
		<div class="flex items-center justify-between px-3 pt-3 pb-1">
			<h2 class="text-sm font-semibold">Files</h2>
			<button
				type="button"
				class="icon-button size-7"
				aria-label="Add files"
				data-tip="Add files"
				disabled={create.running}
				onclick={() => void create.addFiles()}
			>
				<FilePlus size={16} aria-hidden="true" />
			</button>
		</div>
		<CombineFiles combine={create} />
		<div class="flex max-h-[62%] shrink-0 flex-col gap-4 overflow-x-hidden overflow-y-auto border-t border-line p-3">
			<!-- (Before any file is there, the pictures' options can be picked for them.) -->
			{#if create.hasPictures || !create.hasBooks}
				<fieldset class="flex flex-col gap-1.5 text-sm">
					<legend class="mb-1 text-sm font-semibold">Picture pages</legend>
					<PictureOptions
						{settings}
						paper={settings.paper}
						papers={PAPERS}
						onchange={(next) => create.setSettings(next)}
						onpaper={(paper) => create.setSettings({ paper })}
					/>
				</fieldset>
			{/if}
			{#if create.hasBooks}
				<fieldset class="flex flex-col gap-1.5 text-sm" data-book-options>
					<legend class="mb-1 text-sm font-semibold">E-book pages</legend>
					<BookOptions {settings} onchange={(next) => create.setSettings(next)} />
					{#if create.booksWaiting.length > 0}
						<div class="mt-1 flex flex-col items-start gap-2" aria-live="polite">
							{#if create.booksTouched}
								<p class="text-xs text-fg-muted">
									Laying out again undoes your changes to the e-books’ pages: pages you removed come back, and turned and moved ones are as
									they were.
								</p>
							{/if}
							<button type="button" class="button h-7" disabled={busy} onclick={() => void create.layOutBooks()}>Lay out again</button>
						</div>
					{/if}
				</fieldset>
			{/if}
			<fieldset class="flex flex-col gap-1.5">
				<legend class="mb-1 text-sm font-semibold">Bookmarks</legend>
				{#each bookmarkOptions as option (option.value)}
					<label class="flex items-start gap-2 text-sm">
						<input class="mt-0.5" type="radio" bind:group={create.bookmarks} value={option.value} />
						{option.label}
					</label>
				{/each}
			</fieldset>
			<fieldset class="flex flex-col gap-1.5">
				<legend class="mb-1 text-sm font-semibold">Page labels</legend>
				{#each LABEL_OPTIONS as option (option.value)}
					<label class="flex items-start gap-2 text-sm">
						<input class="mt-0.5" type="radio" bind:group={create.labels} value={option.value} />
						{option.label}
					</label>
				{/each}
			</fieldset>
			<label class="flex items-start gap-2 text-sm">
				<input
					class="mt-0.5"
					type="checkbox"
					checked={settings.perFile}
					onchange={(e) => create.setSettings({ perFile: e.currentTarget.checked })}
				/>
				One PDF per file
			</label>
		</div>
		<PaneResizer side="left" bind:width={app.createWidth} shown={paneWidth} limits={CREATE_LIMITS} label="Files and options" />
	</aside>

	<section class="flex min-w-0 flex-1 flex-col" aria-label="Create PDF">
		<div class="flex h-11 shrink-0 items-center gap-1 border-b border-line bg-chrome px-2" role="toolbar" aria-label="Page tools">
			<button type="button" class="button gap-2" disabled={create.running} onclick={() => void create.addFiles()}>
				<FilePlus size={16} aria-hidden="true" />
				Add files…
			</button>
			<span class="mx-1 h-5 w-px bg-line" aria-hidden="true"></span>
			<button
				type="button"
				class="icon-button"
				aria-label="Turn selected pages counter-clockwise"
				data-tip="Turn counter-clockwise (Shift+R)"
				disabled={!hasSelection}
				onclick={() => create.rotate(create.selectedSet, -90)}
			>
				<RotateCcw size={16} aria-hidden="true" />
			</button>
			<button
				type="button"
				class="icon-button"
				aria-label="Turn selected pages clockwise"
				data-tip="Turn clockwise (R)"
				disabled={!hasSelection}
				onclick={() => create.rotate(create.selectedSet, 90)}
			>
				<RotateCw size={16} aria-hidden="true" />
			</button>
			<button
				type="button"
				class="icon-button"
				aria-label="Remove selected pages"
				data-tip="Remove (Del)"
				disabled={!hasSelection}
				onclick={() => create.remove(create.selectedSet)}
			>
				<Trash size={16} aria-hidden="true" />
			</button>
			<span class="mx-1 h-5 w-px bg-line" aria-hidden="true"></span>
			<button
				type="button"
				class="icon-button"
				aria-label="Undo"
				data-tip={app.hint('Undo', 'undo')}
				disabled={!create.canUndo}
				onclick={() => create.undo()}
			>
				<Undo2 size={16} aria-hidden="true" />
			</button>
			<button
				type="button"
				class="icon-button"
				aria-label="Redo"
				data-tip={app.hint('Redo', 'redo')}
				disabled={!create.canRedo}
				onclick={() => create.redo()}
			>
				<Redo2 size={16} aria-hidden="true" />
			</button>
			<span class="mx-1 h-5 w-px bg-line" aria-hidden="true"></span>
			<button
				type="button"
				class="icon-button"
				aria-label="Smaller pages"
				data-tip={app.hint('Smaller pages', 'zoomOut')}
				disabled={create.zoom.smaller === null}
				onclick={() => create.zoom.zoomStep(-1)}
			>
				<ZoomOut size={16} aria-hidden="true" />
			</button>
			<button
				type="button"
				class="icon-button"
				aria-label="Larger pages"
				data-tip={app.hint('Larger pages', 'zoomIn')}
				disabled={create.zoom.larger === null}
				onclick={() => create.zoom.zoomStep(1)}
			>
				<ZoomIn size={16} aria-hidden="true" />
			</button>
			<span class="ml-auto truncate pr-2 text-sm text-fg-muted" aria-live="polite">
				{#if hasSelection}{create.selected.length.toLocaleString()} selected ·
				{/if}{create.summary}
			</span>
		</div>

		{#if create.pages.length === 0}
			<div class="flex min-h-0 flex-1 flex-col items-center justify-center gap-3 bg-canvas p-8 text-center">
				<ImagePlus size={40} aria-hidden="true" class="text-fg-muted" />
				<h2 class="text-lg font-semibold">
					{create.sources.length ? 'Every page was removed' : 'Make a PDF from pictures, e-books and PDFs'}
				</h2>
				<p class="max-w-md text-fg-muted">
					{create.sources.length
						? `Put pages back from the file list, ${app.hint('undo', 'undo')}, or add more files.`
						: 'Add pictures (JPEG, PNG, TIFF, BMP, GIF, JPEG 2000), e-books (EPUB, FB2, MOBI) and PDFs, or drop them here. You can reorder, turn and remove pages before creating; the files themselves are not changed.'}
				</p>
				<button type="button" class="button button-primary gap-2" onclick={() => void create.addFiles()}>
					<FilePlus size={16} aria-hidden="true" />
					Add files…
				</button>
			</div>
		{:else}
			<CombineGrid combine={create} label="Pages of the new PDF" />
		{/if}

		<div class="flex h-14 shrink-0 items-center justify-end gap-2 border-t border-line bg-chrome px-4">
			{#if create.converting && create.laying.progress === null}
				<span class="mr-auto truncate text-sm text-fg-muted" aria-live="polite">Changing the pages…</span>
			{:else if create.combinedAs}
				<span class="mr-auto truncate text-sm text-fg-muted">Created {create.combinedAs}</span>
			{/if}
			<button type="button" class="button" disabled={create.running} onclick={() => void app.closeCreate()}>
				Close
			</button>
			<button
				type="button"
				class="button button-primary"
				disabled={create.pages.length === 0 || busy}
				onclick={() => void create.create()}
			>
				Create
			</button>
		</div>
	</section>
</div>

<CopyProgress
	heading="Creating a PDF"
	progress={create.running ? create.progress : null}
	stopping={create.stopping}
	onstop={() => create.stop()}
/>
<CopyProgress
	heading="Adding files"
	progress={create.reading.progress}
	stopping={create.reading.stopping}
	onstop={() => create.reading.stop()}
/>
<CopyProgress
	heading="Laying out e-books"
	reading="Making the pages"
	progress={create.laying.progress}
	stopping={create.laying.stopping}
	onstop={() => create.laying.stop()}
/>
