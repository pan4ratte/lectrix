<script lang="ts">
	// Insert blank pages (section 6.7): how many, and their size, at first that of the page
	// they go after (of the first page, before it). Where they go is decided before it opens,
	// in the grid of pages, and it says where. One step to undo.
	import { Dialog } from 'bits-ui';
	import { untrack } from 'svelte';

	import Dropdown from '#lib/components/Dropdown.svelte';
	import { held } from '#lib/components/held.svelte.ts';
	import { PAPERS, pagePaperLabel, paperPoints, regionPaper } from '#lib/features/create/options.ts';
	import SizeFields from '#lib/features/create/SizeFields.svelte';
	import { pageName } from '#lib/features/viewer/pagebox.ts';
	import type { CreatePaper } from '#lib/ipc/index.ts';
	import { app } from '#lib/stores/app.svelte.ts';

	import { insertPlace } from './pages.ts';

	/** The most blank pages one insertion adds (pdf-core's `MAX_BLANK_PAGES`). */
	const MOST = 1000;

	const last = held(() => app.blankRequest);
	const request = $derived(last.current);
	const tab = $derived(request ? (app.tabs.find((t) => t.id === request.tabId) ?? null) : null);

	const locale = typeof navigator === 'undefined' ? 'en-US' : navigator.language;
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

	let paper = $state<CreatePaper | 'page'>('page');
	let landscape = $state(false);
	/** The custom size, as typed (points); it starts as the region's paper. */
	let custom = $state<[number, number]>(paperPoints(regionPaper(locale)));
	let countText = $state('1');
	let badSize = $state(false);
	let error = $state('');
	let busy = $state(false);

	// Each time it opens: one page, of the size of the page beside them.
	$effect(() => {
		if (!request) return;
		untrack(() => {
			paper = 'page';
			landscape = false;
			countText = '1';
			error = '';
			busy = false;
		});
	});

	/** The pages' size in points, width first. */
	function size(): [number, number] | null {
		if (paper === 'page') return besideSize ? [besideSize.width, besideSize.height] : null;
		if (paper === 'custom') return custom;
		const [w, h] = paperPoints(paper);
		return landscape ? [h, w] : [w, h];
	}

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		const current = app.blankRequest;
		if (!current || !tab || busy || (paper === 'custom' && badSize)) return;
		const count = /^\s*\d+\s*$/.test(countText) ? Number(countText) : NaN;
		if (!(count >= 1 && count <= MOST)) {
			error = `Enter a number from 1 to ${MOST.toLocaleString()}.`;
			return;
		}
		const sides = size();
		if (!sides) return;
		error = '';
		busy = true;
		const change = await app.apply(tab, {
			kind: 'insertBlankPages',
			at: current.at,
			count,
			width: sides[0],
			height: sides[1]
		});
		busy = false;
		if (!change) return;
		app.blankRequest = null;
		tab.organize?.showRange(current.at, count);
	}
</script>

<Dialog.Root
	open={app.blankRequest !== null}
	onOpenChange={(open) => {
		if (!open && !busy) app.blankRequest = null;
	}}
>
	<Dialog.Portal>
		<Dialog.Overlay class="dialog-overlay" />
		<Dialog.Content class="dialog-content max-h-[calc(100vh-32px)] w-[400px] overflow-x-hidden overflow-y-auto" data-blank-dialog>
			{#if request && tab}
				<Dialog.Title class="text-base font-semibold">Insert blank pages</Dialog.Title>
				<Dialog.Description class="mt-1 text-sm text-fg-muted">
					Into {tab.name}, {insertPlace(request.at, tab.pageCount, tab.displayLabels)}. They are numbered with the pages
					before them.
				</Dialog.Description>
				<form class="mt-4 flex flex-col gap-4" onsubmit={submit}>
					<div class="grid grid-cols-[auto_1fr] items-center gap-x-2 gap-y-1.5 text-sm">
						<label for="blank-count">Pages</label>
						<input
							id="blank-count"
							class="field h-7 w-16 tabular-nums"
							inputmode="numeric"
							bind:value={countText}
							aria-invalid={error !== ''}
							data-blank-count
						/>
						<span aria-hidden="true">Size</span>
						<Dropdown class="h-7 min-w-0" bind:value={paper} label="Size of the pages" options={papers} />
						{#if paper === 'custom'}
							<span aria-hidden="true">Size</span>
							<SizeFields
								width={custom[0]}
								height={custom[1]}
								of="Page"
								field="blank"
								bind:bad={badSize}
								onchange={(side, points) => (custom = side === 'width' ? [points, custom[1]] : [custom[0], points])}
							/>
						{:else if paper !== 'page'}
							<span aria-hidden="true">Orientation</span>
							<Dropdown
								class="h-7 min-w-0"
								value={landscape ? 'landscape' : 'portrait'}
								label="Orientation"
								options={[
									{ value: 'portrait', label: 'Portrait' },
									{ value: 'landscape', label: 'Landscape' }
								]}
								onchange={(v: string) => (landscape = v === 'landscape')}
							/>
						{/if}
					</div>
					{#if error}
						<p class="text-sm text-danger" role="alert">{error}</p>
					{/if}
					<div class="flex justify-end gap-2">
						<button type="button" class="button" disabled={busy} onclick={() => (app.blankRequest = null)}>Cancel</button>
						<button type="submit" class="button button-primary" disabled={busy}>Insert</button>
					</div>
				</form>
			{/if}
		</Dialog.Content>
	</Dialog.Portal>
</Dialog.Root>
