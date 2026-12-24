<script lang="ts">
	// The Compare view's panels (section 6.13), as FineReader's right-hand pane: Compare, with
	// the options, and Differences, listing what was found, in FineReader's groups, to step through,
	// ignore, copy, and save as a report.
	import { ChevronDown, ChevronUp, FileDiff, Files, FileText, FunnelX, ListFilter, ListTree, Minus, Pencil, Plus, Search, Undo2, X } from '@lucide/svelte';
	import { ContextMenu } from 'bits-ui';
	import { tick } from 'svelte';
	import { slide } from 'svelte/transition';

	import PanelEmpty from '#lib/components/PanelEmpty.svelte';
	import { motionMs } from '#lib/components/panes.ts';
	import Segmented from '#lib/components/Segmented.svelte';
	import SwitchRow from '#lib/components/SwitchRow.svelte';
	import type { CompareMode, Difference, DifferenceKind } from '#lib/ipc/index.ts';
	import { app } from '#lib/stores/app.svelte.ts';

	import { KIND_NAMES, countText, pageName, sideText } from './compare.ts';
	import type { CompareState } from './compare.svelte.ts';

	let { compare }: { compare: CompareState } = $props();

	const MODES: { value: CompareMode; label: string; detail: string }[] = [
		{ value: 'automatic', label: 'Automatic', detail: 'The text, and pages without text as images.' },
		{ value: 'text', label: 'Text', detail: 'The words alone.' },
		{ value: 'visual', label: 'Images', detail: 'Each page as a picture.' }
	];
	const modeDetail = $derived(MODES.find((m) => m.value === compare.settings.mode)?.detail ?? '');
	/** The options wait while comparing; what to find is about text. */
	const findable = $derived(!compare.running && compare.settings.mode !== 'visual');

	const result = $derived(compare.result);
	const counts = $derived.by(() => {
		const r = compare.result;
		const out = { inserted: 0, deleted: 0, changed: 0 };
		if (!r) return out;
		r.differences.forEach((d, i) => {
			if (!compare.ignored.has(i)) out[d.kind]++;
		});
		return out;
	});
	const shownCount = $derived(result ? result.differences.length - compare.ignored.size : 0);

	function setOption(key: 'punctuation' | 'oneLetter' | 'margins', on: boolean) {
		compare.settings = { ...compare.settings, [key]: on };
	}

	// ----- the list -----

	let list: HTMLDivElement | undefined = $state();
	/** The row the context menu was opened on. */
	let contextId = $state<number | null>(null);

	const rowId = (id: number) => `compare-difference-${id}`;

	/** The rows a command acts on: the selected ones, if `id` is among them; else `id`. */
	function targets(id: number): number[] {
		return compare.picked.has(id) ? [...compare.picked] : [id];
	}

	function onRowDown(event: PointerEvent, id: number) {
		if (event.button === 2) {
			contextId = id;
			if (!compare.picked.has(id)) compare.select(id, { reveal: 'none' });
			return;
		}
		if (event.button !== 0) return;
		compare.select(id, { add: event.ctrlKey || event.metaKey, range: event.shiftKey });
	}

	async function showCurrent() {
		await tick();
		if (compare.current !== null) document.getElementById(rowId(compare.current))?.scrollIntoView({ block: 'nearest' });
	}

	// The row selected stays in view as the selection moves (keys, the view bar, a mark
	// clicked on a page).
	$effect(() => {
		void compare.current;
		void showCurrent();
	});

	function onListKey(event: KeyboardEvent) {
		if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
			event.preventDefault();
			compare.step(event.key === 'ArrowDown' ? 1 : -1);
		} else if (event.key === 'Home' || event.key === 'End') {
			event.preventDefault();
			const id = event.key === 'Home' ? compare.listed[0] : compare.listed[compare.listed.length - 1];
			if (id !== undefined) compare.select(id);
		} else if (event.key === 'Delete' && compare.current !== null) {
			event.preventDefault();
			compare.ignore(targets(compare.current));
		} else if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'c' && compare.current !== null) {
			event.preventDefault();
			void compare.copy(targets(compare.current));
		} else if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'a') {
			event.preventDefault();
			compare.picked = new Set(compare.listed);
		}
	}

	function pages(d: Difference): string {
		const [a, b] = compare.views;
		const old = pageName(d.old.page, a?.displayLabels ?? null);
		const nw = pageName(d.new.page, b?.displayLabels ?? null);
		return `Page ${old} → ${nw}`;
	}

	// ----- the filter -----

	/** The filter's kinds, in the list's order of icons. */
	const KINDS: readonly DifferenceKind[] = ['inserted', 'deleted', 'changed'];
	let filterOpen = $state(false);
	/** The filter opens and shuts as the annotation list's does (in under 150 ms). */
	const reveal = () => ({ duration: motionMs(140) });

	function toggleKind(kind: DifferenceKind): Set<DifferenceKind> {
		const next = new Set(compare.kinds);
		if (next.has(kind)) next.delete(kind);
		else next.add(kind);
		return next;
	}

	function kindIcon(kind: Difference['kind']) {
		return kind === 'inserted' ? Plus : kind === 'deleted' ? Minus : Pencil;
	}
</script>

{#snippet clearFilters()}
	<button type="button" class="button h-7 gap-1 text-xs" onclick={() => compare.filter(new Set())}>
		<X size={14} aria-hidden="true" />Clear filters
	</button>
{/snippet}

<div class="flex h-full min-h-0 flex-col">
	{#if compare.panel === 'compare'}
		<div id="compare-options" class="option-cards">
			<section class="option-card" aria-labelledby="compare-mode-title">
				<h3 class="option-title" id="compare-mode-title"><Files size={16} aria-hidden="true" />Compare pages by</h3>
				<div class="option-fields">
					<div class="option-field option-wide">
						<Segmented
							fill
							value={compare.settings.mode}
							options={MODES}
							labelledby="compare-mode-title"
							describedby="compare-mode-detail"
							disabled={compare.running}
							onchange={(mode) => (compare.settings = { ...compare.settings, mode: mode as CompareMode })}
						/>
						<p class="option-detail" id="compare-mode-detail">{modeDetail}</p>
					</div>
				</div>
			</section>
			<section class="option-card" aria-labelledby="compare-find-title">
				<h3 class="option-title" id="compare-find-title"><Search size={16} aria-hidden="true" />Find</h3>
				<SwitchRow
					label="Differences in punctuation"
					detail="Commas, full stops, quotes and hyphens"
					checked={compare.settings.punctuation}
					disabled={!findable}
					onchange={(on) => setOption('punctuation', on)}
				/>
				<SwitchRow
					label="One-letter differences"
					detail="A word spelled differently by one letter"
					checked={compare.settings.oneLetter}
					disabled={!findable}
					onchange={(on) => setOption('oneLetter', on)}
				/>
				<SwitchRow
					label="Headers and footers"
					detail="Running titles and page numbers, listed apart from the text"
					checked={compare.settings.margins}
					disabled={!findable}
					onchange={(on) => setOption('margins', on)}
				/>
			</section>
		</div>
	{:else}
		<div id="compare-differences" class="flex min-h-0 flex-1 flex-col">
			<div class="flex h-[40px] shrink-0 items-center gap-1 border-b border-line px-2" role="toolbar" aria-label="Differences">
				<span class="min-w-0 flex-1 truncate pl-1 text-sm" aria-live="polite">
					{#if result}
						{#if compare.position.at >= 0}
							{(compare.position.at + 1).toLocaleString()} of {compare.position.count.toLocaleString()}
						{:else}
							{countText(shownCount)}
						{/if}
					{:else}
						Not compared yet
					{/if}
				</span>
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
				<button
					type="button"
					class="icon-button tool-button"
					aria-label="Group the differences"
					aria-pressed={compare.grouped}
					data-tip={compare.grouped ? 'Ungroup the differences' : 'Group the differences'}
					disabled={!result}
					onclick={() => (compare.grouped = !compare.grouped)}
				>
					<ListTree size={16} aria-hidden="true" />
				</button>
				<button
					type="button"
					class="icon-button tool-button relative"
					aria-label={compare.kinds.size ? `Filter the differences (${compare.kinds.size} picked)` : 'Filter the differences'}
					data-tip="Filter the differences"
					aria-pressed={filterOpen}
					aria-expanded={filterOpen}
					disabled={!result || result.differences.length === 0}
					onclick={() => (filterOpen = !filterOpen)}
				>
					<ListFilter size={16} aria-hidden="true" />
					{#if compare.kinds.size}
						<span class="filter-dot" aria-hidden="true"></span>
					{/if}
				</button>
				<button
					type="button"
					class="icon-button"
					aria-label="Save the report"
					data-tip="Save the report…"
					disabled={!result}
					onclick={() => void compare.saveReport()}
				>
					<FileText size={16} aria-hidden="true" />
				</button>
			</div>

			{#if filterOpen && result && result.differences.length > 0}
				<div class="flex flex-col gap-2 border-b border-line px-2 py-2" role="group" aria-label="Filters" transition:slide={reveal()}>
					<h3 class="filter-heading" id="compare-filter-kinds">Type</h3>
					<div class="flex flex-wrap items-center gap-0.5" role="group" aria-labelledby="compare-filter-kinds">
						{#each KINDS as kind (kind)}
							{@const Icon = kindIcon(kind)}
							<button
								type="button"
								class="icon-button tool-button"
								aria-label={KIND_NAMES[kind]}
								data-tip={KIND_NAMES[kind]}
								aria-pressed={compare.kinds.has(kind)}
								onclick={() => compare.filter(toggleKind(kind))}
							>
								<Icon size={16} aria-hidden="true" class="text-diff-{kind}" />
							</button>
						{/each}
					</div>
					{#if compare.kinds.size}
						<button type="button" class="button h-7 gap-1 self-start text-xs" onclick={() => compare.filter(new Set())}>
							<X size={14} aria-hidden="true" />Clear filters
						</button>
					{/if}
				</div>
			{/if}

			{#if !result}
				<PanelEmpty icon={FileDiff} heading="Not compared yet">Compare the documents to see their differences here.</PanelEmpty>
			{:else if result.differences.length === 0}
				<PanelEmpty icon={FileDiff} heading="No differences found">
					The documents’ text is the same, with the options chosen.
				</PanelEmpty>
			{:else if compare.listed.length === 0 && compare.kinds.size > 0 && !compare.showIgnored}
				<PanelEmpty icon={FunnelX} heading="No matches" action={clearFilters}>No differences match the filters.</PanelEmpty>
			{:else}
				<ContextMenu.Root>
					<ContextMenu.Trigger>
						{#snippet child({ props })}
							<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
							<div
								{...props}
								bind:this={list}
								class="compare-list min-h-0 flex-1 overflow-x-hidden overflow-y-auto"
								role="listbox"
								aria-label="Differences"
								aria-multiselectable="true"
								aria-activedescendant={compare.current === null ? undefined : rowId(compare.current)}
								tabindex="0"
								onkeydown={onListKey}
							>
								{#each compare.sections as section (section.title)}
									{#if compare.grouped}
										<div class="compare-section" role="presentation">
											{section.title}
											<span class="text-fg-muted">{section.ids.filter((id) => !compare.ignored.has(id)).length.toLocaleString()}</span>
										</div>
									{/if}
									{#each section.ids as id (id)}
										{@const d = result.differences[id]!}
										{@const Icon = kindIcon(d.kind)}
										{@const ignored = compare.ignored.has(id)}
										<div
											id={rowId(id)}
											class="compare-row"
											class:compare-row-picked={compare.picked.has(id)}
											class:opacity-60={ignored}
											role="option"
											tabindex="-1"
											aria-selected={compare.picked.has(id)}
											aria-label="{KIND_NAMES[d.kind]}{ignored ? ', ignored' : ''}: {sideText(d.old) || '—'} → {sideText(d.new) || '—'}, {pages(d)}"
											data-compare-row={id}
											onpointerdown={(e) => onRowDown(e, id)}
										>
											<span class="compare-kind text-diff-{d.kind}" data-tip={KIND_NAMES[d.kind]}>
												<Icon size={14} aria-hidden="true" />
											</span>
											<span class="flex min-w-0 flex-1 flex-col gap-0.5">
												<span class="compare-text">
													{#if d.kind !== 'inserted'}
														<span class="text-diff-deleted line-through">{sideText(d.old)}</span>
													{/if}
													{#if d.kind === 'changed'}<span class="text-fg-muted"> → </span>{/if}
													{#if d.kind !== 'deleted'}
														<span class="text-diff-inserted">{sideText(d.new)}</span>
													{/if}
												</span>
												<span class="text-sm text-fg-muted">{pages(d)}{ignored ? ' · Ignored' : ''}</span>
											</span>
											{#if ignored}
												<button
													type="button"
													class="icon-button size-6 shrink-0"
													aria-label="Put back in the list"
													data-tip="Put back"
													onpointerdown={(e) => e.stopPropagation()}
													onclick={() => compare.restore([id])}
												>
													<Undo2 size={14} aria-hidden="true" />
												</button>
											{/if}
										</div>
									{/each}
								{/each}
							</div>
						{/snippet}
					</ContextMenu.Trigger>
					<ContextMenu.Portal>
						<ContextMenu.Content class="menu-content">
							{@const id = contextId ?? compare.current}
							{#if id !== null}
								{#if compare.ignored.has(id)}
									<ContextMenu.Item class="menu-item" onSelect={() => compare.restore(targets(id))}>Put back in the list</ContextMenu.Item>
								{:else}
									<ContextMenu.Item class="menu-item" onSelect={() => compare.ignore(targets(id))}>
										{targets(id).length > 1 ? 'Ignore differences' : 'Ignore difference'}<span class="menu-shortcut">Del</span>
									</ContextMenu.Item>
									<ContextMenu.Item class="menu-item" onSelect={() => compare.ignoreIdentical(id)}>Ignore identical differences</ContextMenu.Item>
								{/if}
								<ContextMenu.Separator class="menu-separator" />
								<ContextMenu.Item class="menu-item" onSelect={() => void compare.copy(targets(id))}>
									{targets(id).length > 1 ? 'Copy differences' : 'Copy difference'}<span class="menu-shortcut">Ctrl+C</span>
								</ContextMenu.Item>
							{/if}
						</ContextMenu.Content>
					</ContextMenu.Portal>
				</ContextMenu.Root>
			{/if}

			{#if result && compare.ignored.size > 0}
				<div class="flex h-[36px] shrink-0 items-center gap-2 border-t border-line px-3 text-sm">
					<span class="min-w-0 flex-1 truncate text-fg-muted">{compare.ignored.size.toLocaleString()} ignored</span>
					<button type="button" class="link-button" onclick={() => (compare.showIgnored = !compare.showIgnored)}>
						{compare.showIgnored ? 'Hide them' : 'Show them'}
					</button>
					<button type="button" class="link-button" onclick={() => compare.restore([...compare.ignored])}>Put all back</button>
				</div>
			{/if}
			{#if result && result.differences.length > 0}
				<p class="sr-only" aria-live="polite">
					{counts.inserted} inserted, {counts.deleted} deleted, {counts.changed} changed
				</p>
			{/if}
		</div>
	{/if}
</div>
