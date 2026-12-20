<script lang="ts">
	// The Create view (section 6.16): the files on the left with the options, in a pane that
	// resizes from its edge as the side panes do, every page of every file in one grid, and
	// the Create button. Files are PDFs and pictures; pictures are made into pages as they
	// are added. Pages can be reordered, turned and removed as in the Combine view; the
	// files are only read, and the new documents open unsaved.
	import { FilePlus, ImagePlus, Redo2, RotateCcw, RotateCw, Trash, Undo2, ZoomIn, ZoomOut } from '@lucide/svelte';

	import Dropdown from '#lib/components/Dropdown.svelte';
	import PaneResizer from '#lib/components/PaneResizer.svelte';
	import { CREATE_LIMITS, shownWidth } from '#lib/components/panes.ts';
	import type { BookmarkMode, CreatePaper, CreateQuality, LabelMode } from '#lib/ipc/index.ts';
	import CombineFiles from '#lib/features/merge/CombineFiles.svelte';
	import CombineGrid from '#lib/features/merge/CombineGrid.svelte';
	import CopyProgress from '#lib/features/merge/CopyProgress.svelte';
	import { app } from '#lib/stores/app.svelte.ts';

	import type { CreateState } from './create.svelte.ts';
	import { PAPERS, QUALITIES, marginOptions, parseSize, sizeLimitsText, sizeText, sizeUnit } from './options.ts';

	let { create }: { create: CreateState } = $props();

	const BOOKMARK_OPTIONS: { value: BookmarkMode; label: string }[] = [
		{ value: 'nest', label: 'One bookmark per PDF, with its bookmarks inside' },
		{ value: 'flat', label: 'Each PDF’s bookmarks as they are' },
		{ value: 'drop', label: 'No bookmarks' }
	];
	const LABEL_OPTIONS: { value: LabelMode; label: string }[] = [
		{ value: 'keep', label: 'Each page keeps its label' },
		{ value: 'continuous', label: 'Number all pages 1, 2, 3…' },
		{ value: 'none', label: 'No page labels' }
	];

	const locale = typeof navigator === 'undefined' ? 'en-US' : navigator.language;
	const hasSelection = $derived(create.selected.length > 0);
	const settings = $derived(create.settings);
	const margins = $derived(marginOptions(locale, settings.margin));
	const qualityDetail = $derived(QUALITIES.find((q) => q.value === settings.quality)?.detail ?? '');
	const busy = $derived(create.running || create.converting);

	/** A custom side that was typed but isn't a size Lectrix takes: which, and the text. */
	let badSide = $state<{ side: 'customWidth' | 'customHeight'; text: string } | null>(null);

	/** Takes a custom side typed in the field, or says what it may be. */
	function setSide(side: 'customWidth' | 'customHeight', input: HTMLInputElement) {
		const points = parseSize(input.value, locale);
		if (points === null) {
			badSide = { side, text: input.value };
			return;
		}
		badSide = null;
		input.value = sizeText(points, locale);
		if (Math.abs(points - settings[side]) >= 0.01) create.setSettings({ [side]: points });
	}

	function enterSends(event: KeyboardEvent) {
		if (event.key === 'Enter') (event.currentTarget as HTMLInputElement).dispatchEvent(new Event('change'));
	}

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
			<fieldset class="flex flex-col gap-1.5">
				<legend class="mb-1 text-sm font-semibold">Picture pages</legend>
				<label class="flex items-start gap-2 text-sm">
					<input
						class="mt-0.5"
						type="radio"
						name="create-page-size"
						checked={settings.pageSize === 'picture'}
						onchange={() => create.setSettings({ pageSize: 'picture' })}
					/>
					Same size as the picture
				</label>
				<label class="flex items-start gap-2 text-sm">
					<input
						class="mt-0.5"
						type="radio"
						name="create-page-size"
						checked={settings.pageSize === 'paper'}
						onchange={() => create.setSettings({ pageSize: 'paper' })}
					/>
					Fit on paper
				</label>
				{#if settings.pageSize === 'paper'}
					<div class="ml-6 grid grid-cols-[auto_1fr] items-center gap-x-2 gap-y-1.5 text-sm">
						<span aria-hidden="true">Paper</span>
						<Dropdown
							class="h-7 min-w-0"
							value={settings.paper}
							label="Paper"
							options={PAPERS}
							onchange={(paper: CreatePaper) => {
								badSide = null;
								create.setSettings({ paper });
							}}
						/>
						{#if settings.paper === 'custom'}
							<span aria-hidden="true">Size</span>
							<div class="flex min-w-0 items-center gap-1.5">
								{#key settings.customWidth}
									<input
										class="field h-7 w-16 min-w-0 tabular-nums"
										inputmode="decimal"
										value={badSide?.side === 'customWidth' ? badSide.text : sizeText(settings.customWidth, locale)}
										aria-label="Paper width, in {sizeUnit(locale) === 'in' ? 'inches' : 'millimetres'}"
										aria-invalid={badSide?.side === 'customWidth'}
										aria-describedby={badSide ? 'create-size-problem' : undefined}
										data-create-width
										onchange={(e) => setSide('customWidth', e.currentTarget)}
										onkeydown={enterSends}
									/>
								{/key}
								<span aria-hidden="true">×</span>
								{#key settings.customHeight}
									<input
										class="field h-7 w-16 min-w-0 tabular-nums"
										inputmode="decimal"
										value={badSide?.side === 'customHeight' ? badSide.text : sizeText(settings.customHeight, locale)}
										aria-label="Paper height, in {sizeUnit(locale) === 'in' ? 'inches' : 'millimetres'}"
										aria-invalid={badSide?.side === 'customHeight'}
										aria-describedby={badSide ? 'create-size-problem' : undefined}
										data-create-height
										onchange={(e) => setSide('customHeight', e.currentTarget)}
										onkeydown={enterSends}
									/>
								{/key}
								<span>{sizeUnit(locale)}</span>
							</div>
							{#if badSide}
								<p id="create-size-problem" class="col-start-2 text-xs text-danger" role="alert">{sizeLimitsText(locale)}</p>
							{/if}
						{/if}
						<span aria-hidden="true">Margins</span>
						<Dropdown
							class="h-7 min-w-0"
							value={margins.value}
							label="Margins"
							options={margins.options}
							onchange={(margin: number) => create.setSettings({ margin })}
						/>
					</div>
				{/if}
				<div class="mt-1.5 grid grid-cols-[auto_1fr] items-center gap-x-2 text-sm">
					<span aria-hidden="true">Quality</span>
					<Dropdown
						class="h-7 min-w-0"
						value={settings.quality}
						label="Picture quality"
						describedby="create-quality-detail"
						options={QUALITIES}
						onchange={(quality: CreateQuality) => create.setSettings({ quality })}
					/>
				</div>
				<p id="create-quality-detail" class="text-xs text-fg-muted">{qualityDetail}</p>
			</fieldset>
			<fieldset class="flex flex-col gap-1.5">
				<legend class="mb-1 text-sm font-semibold">Bookmarks</legend>
				{#each BOOKMARK_OPTIONS as option (option.value)}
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
					{create.sources.length ? 'Every page was removed' : 'Make a PDF from pictures and PDFs'}
				</h2>
				<p class="max-w-md text-fg-muted">
					{create.sources.length
						? `Put pages back from the file list, ${app.hint('undo', 'undo')}, or add more files.`
						: 'Add pictures (JPEG, PNG, TIFF, BMP, GIF, JPEG 2000) and PDFs, or drop them here. You can reorder, turn and remove pages before creating; the files themselves are not changed.'}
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
			{#if create.converting}
				<span class="mr-auto truncate text-sm text-fg-muted" aria-live="polite">Changing the pictures’ pages…</span>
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
