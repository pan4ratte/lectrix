<script lang="ts">
	// A document's pages as a grid to organize (section 6.7), in the viewer's place: the
	// shared page grid, with each page's label under it. Under the pointer, the label has
	// the buttons that turn or delete its page after it, in a bar in the label's place.
	// A right click (or Shift+F10) offers what can be done with the selected pages. A file
	// dragged in from another program shows the gap its pages would go into. The page
	// labels (section 6.3) are set in a dialog over the grid, whose pages show the result.
	// Selecting, dragging and the keys are the grid's (`PageGrid.svelte`); what they do to
	// the document is the state's (`organize.svelte.ts`). The pictures show the pages as the
	// file has them: without the document's visual adjustments, as the Combine view does.
	import { RotateCcw, RotateCw, Trash } from '@lucide/svelte';
	import { ContextMenu } from 'bits-ui';
	import { onMount } from 'svelte';

	import PageGrid from '#lib/components/PageGrid.svelte';
	import { noticeArea } from '#lib/components/noticePlace.svelte.ts';
	import type { GridPicture } from '#lib/components/pagegrid.ts';
	import { copyPage, openExport } from '#lib/features/export/actions.ts';
	import { showLabels } from '#lib/features/labels/actions.ts';
	import CopyProgress from '#lib/features/merge/CopyProgress.svelte';
	import { pageUrl } from '#lib/ipc/index.ts';
	import { app } from '#lib/stores/app.svelte.ts';
	import type { DocTab } from '#lib/stores/doc.svelte.ts';

	import { cropPages, insertBlankPages, insertFromFile, leaveOrganize, replacePages } from './actions.ts';
	import type { GridPage, OrganizeState } from './organize.svelte.ts';
	import { caption as captionOf, describePage } from './pages.ts';

	let { tab, organize }: { tab: DocTab; organize: OrganizeState } = $props();

	let host: HTMLDivElement | undefined = $state();

	function picture(page: GridPage): GridPicture | null {
		const size = tab.pages[page.index];
		if (!size) return null;
		const revision = tab.state.revision;
		return {
			width: size.width,
			height: size.height,
			turn: 0,
			rotation: size.rotation,
			url: (scale) => pageUrl(tab.id, page.index, scale, revision),
			imageKey: (scale) => `${tab.id}:${page.index}:${revision}:${scale}`
		};
	}

	// The menu is for the selected pages (a right click on another page selects it first).
	const picked = $derived(organize.indexes(organize.selected));
	const focused = $derived(organize.focusKey === null ? [] : organize.indexes([organize.focusKey]));
	const many = $derived(picked.length > 1);

	/** What a page's block has besides its picture: 7 px above it, the label's line under
	 * it (36 px, as tall as the bar that shows in its place), and 8 px under that, so the
	 * bar does not sit on the block's edge. */
	const CAPTION_HEIGHT = 51;

	// The keys are the grid's from the start.
	onMount(() => host?.querySelector<HTMLElement>('[role=listbox]')?.focus({ preventScroll: true }));
</script>

<ContextMenu.Root>
	<ContextMenu.Trigger>
		{#snippet child({ props })}
			<div {...props} bind:this={host} class="relative flex min-h-0 min-w-0 flex-1 flex-col" data-organize-view {@attach noticeArea}>
				{#if organize.filePoint}
					<div
						class="pointer-events-none absolute top-3 left-1/2 z-20 -translate-x-1/2 rounded-control border border-line bg-surface-raised px-3 py-1.5 text-sm"
						role="status"
					>
						{organize.editable ? 'Drop PDFs, pictures or e-books between two pages to insert them there' : 'This document’s pages can’t be changed'}
					</div>
				{/if}
				<PageGrid
					items={organize.items}
					model={organize}
					{picture}
					describe={(page) => describePage(page.index, tab.pageCount, tab.displayLabels)}
					label="Pages of {tab.name}"
					idPrefix="organize-page"
					thumb={organize.zoom.thumb}
					renderThumb={organize.zoom.renderThumb}
					onzoom={(factor, notch) => (notch ? organize.zoom.zoomNotch(factor) : organize.zoom.zoomPinch(factor))}
					onlargest={(size) => organize.zoom.setLargest(size)}
					captionHeight={CAPTION_HEIGHT}
					editable={organize.editable}
					reveal={organize.reveal}
					onopen={(page) => leaveOrganize(tab, page.index)}
					dropPoint={organize.filePoint}
					ondropgap={(gap) => (organize.fileGap = gap)}
				>
					{#snippet tools(page: GridPage)}
						<!-- (At most a little wider than the cell, so the bar never reaches out of the grid.) -->
						<span class="page-cell-label px-1.5" style:max-width="{organize.zoom.thumb - 56}px" aria-hidden="true">
							{captionOf(page.index, tab.displayLabels)}
						</span>
						<button
							type="button"
							class="icon-button"
							tabindex="-1"
							aria-label="Rotate counter-clockwise"
							data-tip="Rotate counter-clockwise (Shift+R)"
							onclick={() => organize.rotate(new Set([page.key]), -90)}
						>
							<RotateCcw size={16} aria-hidden="true" />
						</button>
						<button
							type="button"
							class="icon-button"
							tabindex="-1"
							aria-label="Rotate clockwise"
							data-tip="Rotate clockwise (R)"
							onclick={() => organize.rotate(new Set([page.key]), 90)}
						>
							<RotateCw size={16} aria-hidden="true" />
						</button>
						<button
							type="button"
							class="icon-button"
							tabindex="-1"
							aria-label="Delete"
							data-tip="Delete (Del)"
							onclick={() => organize.remove(new Set([page.key]))}
						>
							<Trash size={16} aria-hidden="true" />
						</button>
					{/snippet}
					{#snippet caption(page: GridPage)}
						<!-- Under the pointer its bar shows in its place, with the same words. -->
						<span
							class={[
								'page-cell-label h-[36px] max-w-full shrink-0 px-1 leading-[36px]',
								organize.editable && 'group-hover:invisible'
							]}
							data-page-caption
						>
							{captionOf(page.index, tab.displayLabels)}
						</span>
					{/snippet}
				</PageGrid>
			</div>
		{/snippet}
	</ContextMenu.Trigger>
	<ContextMenu.Portal>
		<ContextMenu.Content class="menu-content">
			<ContextMenu.Item
				class="menu-item"
				disabled={!organize.editable || !picked.length}
				onSelect={() => organize.rotate(organize.selectedSet, 90)}
			>
				Rotate clockwise<span class="menu-shortcut">R</span>
			</ContextMenu.Item>
			<ContextMenu.Item
				class="menu-item"
				disabled={!organize.editable || !picked.length}
				onSelect={() => organize.rotate(organize.selectedSet, -90)}
			>
				Rotate counter-clockwise<span class="menu-shortcut">Shift+R</span>
			</ContextMenu.Item>
			<ContextMenu.Item class="menu-item" disabled={!organize.editable || !picked.length} onSelect={() => cropPages(tab, picked)}>
				{many ? `Crop ${picked.length.toLocaleString()} pages…` : 'Crop page…'}{#if app.shortcut('cropPages')}<span
						class="menu-shortcut">{app.shortcut('cropPages')}</span
					>{/if}
			</ContextMenu.Item>
			<ContextMenu.Item
				class="menu-item"
				disabled={!organize.editable || !picked.length}
				onSelect={() => organize.remove(organize.selectedSet)}
			>
				{many ? `Delete ${picked.length.toLocaleString()} pages…` : 'Delete page…'}<span class="menu-shortcut">Del</span>
			</ContextMenu.Item>
			<ContextMenu.Separator class="menu-separator" />
			<ContextMenu.Item class="menu-item" disabled={!picked.length} onSelect={() => organize.extract(organize.selectedSet)}>
				{many ? `Extract ${picked.length.toLocaleString()} pages into a new document` : 'Extract page into a new document'}
			</ContextMenu.Item>
			<ContextMenu.Item class="menu-item" disabled={picked.length !== 1} onSelect={() => void copyPage(tab, picked[0])} data-copy-page>
				Copy page as image{#if app.shortcut('copyPageImage')}<span class="menu-shortcut">{app.shortcut('copyPageImage')}</span>{/if}
			</ContextMenu.Item>
			<ContextMenu.Item class="menu-item" disabled={!picked.length} onSelect={() => openExport(tab, { selected: picked })}>
				{many ? `Export ${picked.length.toLocaleString()} pages as images…` : 'Export page as image…'}
			</ContextMenu.Item>
			<ContextMenu.Item
				class="menu-item"
				disabled={!organize.editable || !picked.length}
				onSelect={() => void insertFromFile(tab, picked[0])}
			>
				Insert pages from file before…
			</ContextMenu.Item>
			<ContextMenu.Item
				class="menu-item"
				disabled={!organize.editable}
				onSelect={() => void insertFromFile(tab, picked.length ? picked[picked.length - 1]! + 1 : undefined)}
			>
				Insert pages from file after…{#if app.shortcut('insertPages')}<span class="menu-shortcut">{app.shortcut('insertPages')}</span>{/if}
			</ContextMenu.Item>
			<ContextMenu.Item
				class="menu-item"
				disabled={!organize.editable || !picked.length}
				onSelect={() => void insertBlankPages(tab, picked[0])}
			>
				Insert blank pages before…
			</ContextMenu.Item>
			<ContextMenu.Item
				class="menu-item"
				disabled={!organize.editable}
				onSelect={() => void insertBlankPages(tab, picked.length ? picked[picked.length - 1]! + 1 : undefined)}
			>
				Insert blank pages after…{#if app.shortcut('insertBlankPages')}<span class="menu-shortcut"
						>{app.shortcut('insertBlankPages')}</span
					>{/if}
			</ContextMenu.Item>
			<ContextMenu.Item
				class="menu-item"
				disabled={!organize.editable || !picked.length}
				onSelect={() => void replacePages(tab, picked)}
			>
				{many ? `Replace ${picked.length.toLocaleString()} pages…` : 'Replace page…'}{#if app.shortcut('replacePages')}<span
						class="menu-shortcut">{app.shortcut('replacePages')}</span
					>{/if}
			</ContextMenu.Item>
			<ContextMenu.Separator class="menu-separator" />
			<ContextMenu.Item class="menu-item" disabled={!tab.canEditLabels || !picked.length} onSelect={() => void showLabels(tab)}>
				Page labels…{#if app.shortcut('showLabels')}<span class="menu-shortcut">{app.shortcut('showLabels')}</span>{/if}
			</ContextMenu.Item>
			<ContextMenu.Separator class="menu-separator" />
			<ContextMenu.Item
				class="menu-item"
				disabled={focused.length === 0}
				onSelect={() => focused[0] !== undefined && leaveOrganize(tab, focused[0])}
			>
				Read from this page<span class="menu-shortcut">Enter</span>
			</ContextMenu.Item>
		</ContextMenu.Content>
	</ContextMenu.Portal>
</ContextMenu.Root>

<CopyProgress
	heading="Extracting pages"
	progress={organize.extracting?.progress ?? null}
	stopping={organize.extracting?.stopping ?? false}
	onstop={() => organize.stopExtract()}
/>
<CopyProgress
	heading="Splitting the document"
	progress={organize.splitting?.progress ?? null}
	stopping={organize.splitting?.stopping ?? false}
	onstop={() => organize.stopSplit()}
/>
