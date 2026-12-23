<script lang="ts">
	// Split a document into files (section 6.7): every so many pages, at its top-level
	// bookmarks, at the pages selected in the grid, or into files of at most so many
	// megabytes. The files go into a folder asked for next; the document is not changed.
	import { Dialog } from 'bits-ui';
	import { untrack } from 'svelte';

	import { held } from '#lib/components/held.svelte.ts';
	import type { SplitInput } from '#lib/ipc/index.ts';
	import { app } from '#lib/stores/app.svelte.ts';

	import { splitCount } from './pages.ts';

	/** The sizes a split by size takes, in megabytes (`SPLIT_MEGABYTES` in Rust). */
	const MIN_MB = 0.1;
	const MAX_MB = 10_000;

	const last = held(() => app.splitRequest);
	const request = $derived(last.current);
	const tab = $derived(request ? (app.tabs.find((t) => t.id === request.tabId) ?? null) : null);

	/** The pages the top-level bookmarks lead to. */
	const bookmarkPages = $derived(
		(tab?.outline.items ?? []).flatMap((b) => (b.target.kind === 'page' ? [b.target.page] : []))
	);
	/** The selected pages that start a part (the first page starts one anyway). */
	const starts = $derived((request?.selected ?? []).filter((p) => p > 0));

	let method = $state<'pageCount' | 'bookmarks' | 'atPages' | 'size'>('pageCount');
	let everyText = $state('1');
	let sizeText = $state('10');
	let error = $state('');

	$effect(() => {
		if (!request) return;
		untrack(() => {
			method = starts.length > 0 ? 'atPages' : 'pageCount';
			error = '';
		});
	});

	const every = $derived(/^\s*\d+\s*$/.test(everyText) ? Number(everyText) : NaN);
	/** The megabytes typed (a comma is a decimal point too), or NaN. */
	const megabytes = $derived.by(() => {
		const text = sizeText.trim().replace(',', '.');
		return /^\d+(\.\d*)?$|^\.\d+$/.test(text) ? Number(text) : NaN;
	});
	const by = $derived<SplitInput>(
		method === 'pageCount'
			? { kind: 'pageCount', pages: every >= 1 ? every : 0 }
			: method === 'bookmarks'
				? { kind: 'bookmarks' }
				: method === 'atPages'
					? { kind: 'atPages', pages: starts }
					: { kind: 'size', megabytes: megabytes >= MIN_MB && megabytes <= MAX_MB ? megabytes : 0 }
	);
	const files = $derived(tab ? splitCount(tab.pageCount, by, bookmarkPages) : 0);

	function submit(event: SubmitEvent) {
		event.preventDefault();
		if (!app.splitRequest || !tab) return;
		if (method === 'pageCount' && !(every >= 1)) {
			error = 'Enter how many pages each file has, from 1.';
			return;
		}
		if (method === 'size' && !(megabytes >= MIN_MB && megabytes <= MAX_MB)) {
			error = `Enter a size from ${MIN_MB.toLocaleString()} to ${MAX_MB.toLocaleString()} MB.`;
			return;
		}
		if (files !== null && files < 2) {
			error = 'That would leave the document in one file.';
			return;
		}
		error = '';
		app.splitRequest = null;
		tab.organize?.split($state.snapshot(by));
	}
</script>

<Dialog.Root
	open={app.splitRequest !== null}
	onOpenChange={(open) => {
		if (!open) app.splitRequest = null;
	}}
>
	<Dialog.Portal>
		<Dialog.Overlay class="dialog-overlay" />
		<Dialog.Content class="dialog-content max-h-[calc(100vh-32px)] w-[440px] overflow-x-hidden overflow-y-auto" data-split-dialog>
			{#if request && tab}
				<Dialog.Title class="truncate text-base font-semibold">Split {tab.name}</Dialog.Title>
				<Dialog.Description class="mt-1 text-sm text-fg-muted">
					Into files in a folder you pick next, with the pages’ annotations, links and bookmarks. The document itself isn’t
					changed.
				</Dialog.Description>
				<form class="mt-4 flex flex-col gap-4" onsubmit={submit}>
					<fieldset class="flex flex-col gap-2 text-sm">
						<legend class="mb-1 text-sm font-medium">A new file starts</legend>
						<label class="flex items-center gap-2">
							<input type="radio" bind:group={method} value="pageCount" />
							Every
							<input
								class="field h-7 w-16 tabular-nums"
								inputmode="numeric"
								bind:value={everyText}
								onfocus={() => (method = 'pageCount')}
								aria-label="Pages in each file"
								aria-invalid={error !== '' && method === 'pageCount'}
								data-split-every
							/>
							{every === 1 ? 'page' : 'pages'}
						</label>
						<label class="flex items-center gap-2">
							<input type="radio" bind:group={method} value="bookmarks" disabled={bookmarkPages.length === 0} />
							<span class:text-fg-muted={bookmarkPages.length === 0}>
								At each top-level bookmark{bookmarkPages.length === 0 ? ' (the document has none)' : ''}
							</span>
						</label>
						<label class="flex items-center gap-2">
							<input type="radio" bind:group={method} value="atPages" disabled={starts.length === 0} />
							<span class:text-fg-muted={starts.length === 0}>
								At each selected page{starts.length === 0 ? ' (select where files start)' : ''}
							</span>
						</label>
						<label class="flex items-center gap-2">
							<input type="radio" bind:group={method} value="size" />
							When a file would be larger than
							<input
								class="field h-7 w-16 tabular-nums"
								inputmode="decimal"
								bind:value={sizeText}
								onfocus={() => (method = 'size')}
								aria-label="Largest file, in megabytes"
								aria-invalid={error !== '' && method === 'size'}
								data-split-size
							/>
							MB
						</label>
					</fieldset>
					<p class="text-sm text-fg-muted" aria-live="polite" data-split-files>
						{#if files === null}
							As many files as that takes, named after the document. A page larger than that gets a file of its own.
						{:else if files >= 2}
							Makes {files.toLocaleString()} files, named after {method === 'bookmarks' ? 'their bookmarks' : 'the document'}.
						{:else}
							That leaves the document in one file.
						{/if}
					</p>
					{#if error}
						<p class="text-sm text-danger" role="alert">{error}</p>
					{/if}
					<div class="flex justify-end gap-2">
						<button type="button" class="button" onclick={() => (app.splitRequest = null)}>Cancel</button>
						<button type="submit" class="button button-primary">Split…</button>
					</div>
				</form>
			{/if}
		</Dialog.Content>
	</Dialog.Portal>
</Dialog.Root>
