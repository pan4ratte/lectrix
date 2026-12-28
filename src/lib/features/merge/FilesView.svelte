<script lang="ts">
	// The view Combine files (section 6.4) and Create PDF (section 6.16) share: the files in a
	// pane at the left and the settings in one at the right, and between them every page of
	// every file in one grid, under a toolbar that ends with the button that makes the new PDF.
	// Pages can be reordered, turned and removed; the files are only read.
	import {
		ArrowDownUp,
		FilePlus,
		Files,
		Redo2,
		RotateCcw,
		RotateCw,
		SlidersHorizontal,
		Trash,
		Undo2,
		ZoomIn,
		ZoomOut
	} from '@lucide/svelte';
	import type { Component, Snippet } from 'svelte';

	import PanelEmpty from '#lib/components/PanelEmpty.svelte';
	import { noticeArea } from '#lib/components/noticePlace.svelte.ts';
	import ToolPane from '#lib/components/ToolPane.svelte';
	import ViewToolbar from '#lib/components/ViewToolbar.svelte';
	import { app } from '#lib/stores/app.svelte.ts';

	import type { CombineState } from './combine.svelte.ts';
	import CombineFiles from './CombineFiles.svelte';
	import CombineGrid from './CombineGrid.svelte';

	interface Props {
		combine: CombineState;
		/** The view's name: "Combine files". */
		name: string;
		/** Files have colours that tell their pages apart. */
		colors?: boolean;
		/** Names the grid for screen readers. */
		gridLabel: string;
		/** What the view shows with no file: an icon, a heading and a line on what to add. */
		icon: Component<{ size?: number; class?: string; 'aria-hidden'?: boolean | 'true' }>;
		heading: string;
		hint: string;
		/** What is going on now, in the place of the count of pages. */
		status?: string | null;
		/** What was made last, in that place until something changes. */
		done?: string | null;
		/** The button that makes the new PDF. */
		action: string;
		/** It can't be pressed now. */
		busy: boolean;
		onaction: () => void;
		/** The settings' cards. */
		settings: Snippet;
	}

	let { combine, name, colors = false, gridLabel, icon: Icon, heading, hint, status = null, done = null, action, busy, onaction, settings }: Props = $props();

	const hasSelection = $derived(combine.selected.length > 0);

	const FILES_TABS = [{ id: 'files', label: 'Files', icon: Files }];
	const SETTINGS_TABS = [{ id: 'settings', label: 'Settings', icon: SlidersHorizontal }];
</script>

{#snippet rule()}
	<span class="mx-1 h-5 w-px bg-line" aria-hidden="true"></span>
{/snippet}

<div class="relative flex min-h-0 flex-1" data-files-view>
	<ToolPane pane="files" side="left" label="Files" tabs={FILES_TABS} active="files">
		<div class="flex shrink-0 items-center gap-1 border-b border-line px-2 py-[6px]">
			<h2 class="flex-1 px-1 text-xs font-semibold tracking-wide text-fg-muted uppercase">Files</h2>
			<button
				type="button"
				class="icon-button"
				aria-label="Reverse the order of the files"
				data-tip="Reverse the order"
				disabled={combine.running || combine.sources.length < 2}
				onclick={() => combine.reverseFiles()}
			>
				<ArrowDownUp size={16} aria-hidden="true" />
			</button>
		</div>
		{#if combine.sources.length === 0}
			<PanelEmpty icon={Files} heading="No files">Add files, or drop them here.</PanelEmpty>
		{:else}
			<CombineFiles {combine} {colors} />
		{/if}
	</ToolPane>

	<section class="flex min-w-0 flex-1 flex-col" aria-label={name} {@attach noticeArea}>
		<ViewToolbar label="{name}: tools" left="files" right="settings">
			<button type="button" class="bar-button" disabled={combine.running} onclick={() => void combine.addFiles()}>
				<FilePlus size={16} aria-hidden="true" />Add files…
			</button>
			{@render rule()}
			<button
				type="button"
				class="icon-button"
				aria-label="Turn selected pages counter-clockwise"
				data-tip="Turn counter-clockwise (Shift+R)"
				disabled={!hasSelection}
				onclick={() => combine.rotate(combine.selectedSet, -90)}
			>
				<RotateCcw size={16} aria-hidden="true" />
			</button>
			<button
				type="button"
				class="icon-button"
				aria-label="Turn selected pages clockwise"
				data-tip="Turn clockwise (R)"
				disabled={!hasSelection}
				onclick={() => combine.rotate(combine.selectedSet, 90)}
			>
				<RotateCw size={16} aria-hidden="true" />
			</button>
			<button
				type="button"
				class="icon-button"
				aria-label="Remove selected pages"
				data-tip="Remove (Del)"
				disabled={!hasSelection}
				onclick={() => combine.remove(combine.selectedSet)}
			>
				<Trash size={16} aria-hidden="true" />
			</button>
			{@render rule()}
			<button
				type="button"
				class="icon-button"
				aria-label="Undo"
				data-tip={app.hint('Undo', 'undo')}
				disabled={!combine.canUndo}
				onclick={() => combine.undo()}
			>
				<Undo2 size={16} aria-hidden="true" />
			</button>
			<button
				type="button"
				class="icon-button"
				aria-label="Redo"
				data-tip={app.hint('Redo', 'redo')}
				disabled={!combine.canRedo}
				onclick={() => combine.redo()}
			>
				<Redo2 size={16} aria-hidden="true" />
			</button>
			{@render rule()}
			<button
				type="button"
				class="icon-button"
				aria-label="Smaller pages"
				data-tip={app.hint('Smaller pages', 'zoomOut')}
				disabled={combine.zoom.smaller === null}
				onclick={() => combine.zoom.zoomStep(-1)}
			>
				<ZoomOut size={16} aria-hidden="true" />
			</button>
			<button
				type="button"
				class="icon-button"
				aria-label="Larger pages"
				data-tip={app.hint('Larger pages', 'zoomIn')}
				disabled={combine.zoom.larger === null}
				onclick={() => combine.zoom.zoomStep(1)}
			>
				<ZoomIn size={16} aria-hidden="true" />
			</button>
			<!-- (Together where the toolbar wraps, and with no line before them, which would then
			     hang at the end of the first row.) -->
			<div class="flex min-w-0 items-center gap-1 px-[6px]">
				<span class="min-w-0 truncate px-1 tabular-nums" aria-live="polite">
					{#if status}
						{status}
					{:else if hasSelection}
						<!-- (No longer than the count of pages, or picking a page could wrap the toolbar.) -->
						{combine.selected.length.toLocaleString()} of {combine.pages.length.toLocaleString()} selected
					{:else if done}
						{done}
					{:else}
						{combine.summary}
					{/if}
				</span>
				{@render rule()}
				<button type="button" class="button button-primary h-[28px]" disabled={combine.pages.length === 0 || busy} onclick={onaction}>
					{action}
				</button>
			</div>
		</ViewToolbar>

		{#if combine.pages.length === 0}
			<div class="flex min-h-0 flex-1 flex-col items-center justify-center gap-3 bg-canvas p-8 text-center">
				<Icon size={40} aria-hidden="true" class="text-fg-muted" />
				<h2 class="text-lg font-semibold">{combine.sources.length ? 'Every page was removed' : heading}</h2>
				<p class="max-w-md text-fg-muted">
					{combine.sources.length ? `Put pages back from the file list, ${app.hint('undo', 'undo')}, or add more files.` : hint}
				</p>
				<button type="button" class="button button-primary gap-2" onclick={() => void combine.addFiles()}>
					<FilePlus size={16} aria-hidden="true" />
					Add files…
				</button>
			</div>
		{:else}
			<CombineGrid {combine} {colors} label={gridLabel} />
		{/if}
	</section>

	<ToolPane pane="settings" side="right" label="Settings" tabs={SETTINGS_TABS} active="settings">
		<div class="option-cards" data-view-settings>
			{@render settings()}
		</div>
	</ToolPane>
</div>
