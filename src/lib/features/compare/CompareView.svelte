<script lang="ts">
	// The Compare view (section 6.13), as ABBYY FineReader's Compare Documents lays it out:
	// the two documents side by side, each in a pane of its own (empty until a file is
	// opened or dropped there, or a document open in a tab is picked), read only, with the
	// differences marked on their pages; a bar to step through the differences, zoom and
	// compare; and at the right the pane with the options and the list of differences, which
	// hides and resizes as the side panes do. The panes scroll and zoom together.
	import { ArrowLeftRight, ChevronDown, ChevronUp, FileDiff, FileText, FolderOpen, Link2, Link2Off, Save, SlidersHorizontal, X, ZoomIn, ZoomOut } from '@lucide/svelte';
	import { untrack } from 'svelte';

	import ProgressBar from '#lib/components/ProgressBar.svelte';
	import { noticeArea } from '#lib/components/noticePlace.svelte.ts';
	import ToolPane from '#lib/components/ToolPane.svelte';
	import ViewToolbar from '#lib/components/ViewToolbar.svelte';
	import Viewer from '#lib/features/viewer/Viewer.svelte';
	import { app } from '#lib/stores/app.svelte.ts';

	import { progressText, type Side } from './compare.ts';
	import type { CompareState } from './compare.svelte.ts';
	import ComparePanel from './ComparePanel.svelte';

	let { compare }: { compare: CompareState } = $props();

	const SLOTS = [
		{ slot: 0, side: 'old', title: 'First document', hint: 'The earlier version, as a rule.' },
		{ slot: 1, side: 'new', title: 'Second document', hint: 'The later version, compared with the first.' }
	] as const;

	const progress = $derived(progressText(compare.progress));
	/** The panels. Differences opens once there are differences to list: not before the
	 * documents are compared, nor while they are compared again. */
	const tabs = $derived([
		{ id: 'compare', label: 'Compare', icon: SlidersHorizontal },
		{ id: 'differences', label: 'Differences', icon: FileDiff, disabled: compare.result === null }
	]);

	/** The pane the zoom buttons act on: the one pressed last. */
	let focus = $state<Side>('old');
	const focused = $derived(compare.view(focus) ?? compare.view('old') ?? compare.view('new'));

	/** The documents open in tabs, to pick one for an empty slot. */
	const openDocs = $derived(app.documents.filter((d) => !d.untitled));

	// Either pane's zoom changed: the other takes it.
	$effect(() => {
		for (const view of compare.views) if (view) void [view.zoom, view.zoomMode];
		untrack(() => compare.zoomed());
	});
</script>

<div class="relative flex min-h-0 flex-1">
	<section class="flex min-w-0 flex-1 flex-col" aria-label="Compare documents" {@attach noticeArea}>
		<ViewToolbar label="Compare" right="compare">
			<button
				type="button"
				class="icon-button"
				aria-label="Previous difference"
				data-tip={app.hint('Previous difference', 'previousDifference')}
				disabled={compare.listed.length === 0}
				onclick={() => compare.step(-1)}
			>
				<ChevronUp size={16} aria-hidden="true" />
			</button>
			<button
				type="button"
				class="icon-button"
				aria-label="Next difference"
				data-tip={app.hint('Next difference', 'nextDifference')}
				disabled={compare.listed.length === 0}
				onclick={() => compare.step(1)}
			>
				<ChevronDown size={16} aria-hidden="true" />
			</button>
			<span class="min-w-[88px] px-1 text-sm text-fg-muted" aria-live="polite">
				{#if compare.position.count > 0 && compare.position.at >= 0}
					{(compare.position.at + 1).toLocaleString()} of {compare.position.count.toLocaleString()}
				{:else if compare.result}
					{compare.position.count.toLocaleString()} found
				{/if}
			</span>
			<span class="mx-1 h-5 w-px bg-line" aria-hidden="true"></span>
			<button
				type="button"
				class="icon-button"
				aria-label="Zoom out"
				data-tip={app.hint('Zoom out', 'zoomOut')}
				disabled={!focused}
				onclick={() => focused?.viewer?.zoomStep(-1)}
			>
				<ZoomOut size={16} aria-hidden="true" />
			</button>
			<button
				type="button"
				class="icon-button"
				aria-label="Zoom in"
				data-tip={app.hint('Zoom in', 'zoomIn')}
				disabled={!focused}
				onclick={() => focused?.viewer?.zoomStep(1)}
			>
				<ZoomIn size={16} aria-hidden="true" />
			</button>
			<button type="button" class="bar-button" disabled={!focused} onclick={() => focused?.viewer?.fit('fitWidth')}>
				Fit width
			</button>
			<span class="mx-1 h-5 w-px bg-line" aria-hidden="true"></span>
			<button
				type="button"
				class="bar-button tool-button"
				aria-pressed={compare.locked}
				data-tip={compare.locked ? 'Scroll the documents separately' : 'Scroll the documents together'}
				onclick={() => compare.setLocked(!compare.locked)}
			>
				{#if compare.locked}<Link2 size={16} aria-hidden="true" />{:else}<Link2Off size={16} aria-hidden="true" />{/if}
				Scroll together
			</button>
			<button
				type="button"
				class="bar-button"
				disabled={compare.running || (!compare.views[0] && !compare.views[1])}
				onclick={() => compare.swap()}
			>
				<ArrowLeftRight size={16} aria-hidden="true" />
				Swap documents
			</button>
			<!-- (No line before it, which would hang at the end of the first row where the bar wraps.) -->
			<div class="flex min-w-0 items-center gap-2 px-[6px]">
				{#if compare.running}
					<ProgressBar class="w-[96px]" value={progress.share === null ? null : progress.share * 100} label="Comparing" />
					<span class="min-w-0 truncate tabular-nums" aria-live="polite">{compare.stopping ? 'Stopping…' : progress.text}</span>
					<button type="button" class="button h-[28px]" disabled={compare.stopping} onclick={() => compare.stop()}>Stop</button>
				{:else}
					<button
						type="button"
						class="button button-primary h-[28px]"
						disabled={!compare.ready}
						data-compare-run
						onclick={() => void compare.run()}
					>
						{compare.result ? 'Compare again' : 'Compare'}
					</button>
				{/if}
			</div>
		</ViewToolbar>

		<div class="flex min-h-0 flex-1" data-compare-panes>
			{#each SLOTS as s (s.slot)}
				{@const view = compare.views[s.slot]}
				{#if s.slot === 1}
					<div class="w-px shrink-0 bg-line" aria-hidden="true"></div>
				{/if}
				<section
					class="flex min-h-0 min-w-0 flex-1 basis-0 flex-col"
					aria-label={s.title}
					data-compare-pane={s.side}
					onpointerdowncapture={() => (focus = s.side)}
					onfocusin={() => (focus = s.side)}
				>
					<div class="compare-header" class:compare-header-focused={view !== null && focus === s.side}>
						<span class="shrink-0 text-fg-muted">{s.title}</span>
						{#if view}
							<span class="min-w-0 flex-1 truncate font-semibold" data-tip={view.path}>{view.name}</span>
							<button
								type="button"
								class="icon-button shrink-0"
								aria-label="Save {view.name} with the differences"
								data-tip="Save with the differences marked…"
								disabled={!compare.result}
								onclick={() => void compare.saveAnnotated(s.side)}
							>
								<Save size={14} aria-hidden="true" />
							</button>
							<button
								type="button"
								class="icon-button shrink-0"
								aria-label="Open another document as the {s.title.toLowerCase()}"
								data-tip="Open another document…"
								disabled={compare.running || compare.opening[s.slot]}
								onclick={() => void compare.open(s.slot)}
							>
								<FolderOpen size={14} aria-hidden="true" />
							</button>
							<button
								type="button"
								class="icon-button shrink-0"
								aria-label="Remove {view.name}"
								data-tip="Remove"
								disabled={compare.running}
								onclick={() => compare.remove(s.slot)}
							>
								<X size={14} aria-hidden="true" />
							</button>
						{:else}
							<span class="flex-1"></span>
						{/if}
					</div>
					{#if view}
						{#key view.key}
							<div class="relative flex min-h-0 min-w-0 flex-1 flex-col">
								<Viewer tab={view} />
							</div>
						{/key}
					{:else}
						<div class="compare-slot" data-compare-slot={s.slot}>
							<FileText size={40} aria-hidden="true" class="text-fg-muted" />
							<h2 class="text-lg font-semibold">{s.title}</h2>
							<p class="max-w-xs text-fg-muted">{s.hint} Drop a PDF here, or open one.</p>
							<button
								type="button"
								class="button button-primary gap-2"
								disabled={compare.opening[s.slot]}
								onclick={() => void compare.open(s.slot)}
							>
								<FolderOpen size={16} aria-hidden="true" />
								{compare.opening[s.slot] ? 'Opening…' : 'Open…'}
							</button>
							{#if openDocs.length > 0}
								<p class="mt-2 text-sm text-fg-muted">Or a document that is open:</p>
								<div class="compare-open-docs">
									{#each openDocs.slice(0, 6) as doc (doc.id)}
										<button
											type="button"
											class="compare-open-doc"
											disabled={compare.opening[s.slot]}
											data-tip={doc.path}
											onclick={() => void compare.openTab(s.slot, doc.id)}
										>
											<FileText size={14} aria-hidden="true" class="shrink-0 text-fg-muted" />
											<span class="truncate">{doc.name}</span>
										</button>
									{/each}
								</div>
							{/if}
						</div>
					{/if}
				</section>
			{/each}
		</div>
	</section>

	<ToolPane
		pane="compare"
		side="right"
		label="Compare options and differences"
		{tabs}
		active={compare.panel}
		onpick={(id) => (compare.panel = id === 'differences' ? 'differences' : 'compare')}
	>
		<ComparePanel {compare} />
	</ToolPane>
</div>
