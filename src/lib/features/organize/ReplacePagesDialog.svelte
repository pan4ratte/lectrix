<script lang="ts">
	// Replace pages (section 6.7): which pages of the file picked go over the pages selected,
	// one for each, in order. The pages keep their places, labels, annotations and what leads
	// to them, and show the new pages; the new pages' comments come along. One step to undo.
	import { Dialog } from 'bits-ui';
	import { untrack } from 'svelte';

	import { held } from '#lib/components/held.svelte.ts';
	import { parsePageRanges } from '#lib/features/viewer/ranges.ts';
	import { pageName } from '#lib/features/viewer/pagebox.ts';
	import { cancelMerge } from '#lib/ipc/index.ts';
	import { app } from '#lib/stores/app.svelte.ts';

	import { pagesNamed, replacementDefault } from './pages.ts';

	const last = held(() => (app.insertRequest?.replace ? app.insertRequest : null));
	const request = $derived(last.current);
	const tab = $derived(request ? (app.tabs.find((t) => t.id === request.tabId) ?? null) : null);
	const source = $derived(request?.sources[0] ?? null);
	const pages = $derived(request?.replace ?? []);
	const available = $derived(source?.pages.length ?? 0);
	/** One page for one: nothing to ask. */
	const plain = $derived(pages.length === 1 && available === 1);

	let rangeText = $state('');
	let error = $state('');
	let busy = $state(false);
	let stopping = $state(false);

	$effect(() => {
		if (!request) return;
		untrack(() => {
			rangeText = replacementDefault(pages.length, available);
			error = '';
			busy = false;
			stopping = false;
		});
	});

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		if (!app.insertRequest?.replace || !source || busy) return;
		const picked = plain ? [0] : parsePageRanges(rangeText, available);
		if (!picked?.length || picked.length !== pages.length) {
			const want = pages.length === 1 ? '1 page' : `${pages.length.toLocaleString()} pages`;
			error =
				available < pages.length
					? `${source.name} has ${available === 1 ? '1 page' : `${available.toLocaleString()} pages`}: select as many pages to replace, or pick a file with more.`
					: `Enter ${want} between 1 and ${available.toLocaleString()}, for example ${replacementDefault(pages.length, available)}.`;
			return;
		}
		error = '';
		busy = true;
		await app.replacePages(picked);
		busy = false;
	}
</script>

<Dialog.Root
	open={app.insertRequest?.replace !== undefined}
	onOpenChange={(open) => {
		if (!open && !busy) app.cancelInsert();
	}}
>
	<Dialog.Portal>
		<Dialog.Overlay class="dialog-overlay" />
		<Dialog.Content class="dialog-content max-h-[calc(100vh-32px)] w-[440px] overflow-x-hidden overflow-y-auto" data-replace-dialog>
			{#if request && tab && source}
				<Dialog.Title class="truncate text-base font-semibold">
					Replace {pagesNamed(pages, tab.displayLabels)}
				</Dialog.Title>
				<Dialog.Description class="mt-1 text-sm text-fg-muted">
					{#if source.kind === 'picture'}
						With {source.name}, filling a page the size of page {pageName(pages[0]!, tab.displayLabels)}.
					{:else}
						With pages of {source.name}.
					{/if}
					{pages.length === 1 ? 'The page keeps' : 'Each page keeps'} its place, its label, its comments and the links and
					bookmarks that lead to it. The new {pages.length === 1 ? 'page’s' : 'pages’'} comments come too, not
					{pages.length === 1 ? 'its' : 'their'} links or form fields.
				</Dialog.Description>
				<form class="mt-4 flex flex-col gap-4" onsubmit={submit}>
					{#if !plain}
						<label class="flex items-center gap-2 text-sm">
							With pages
							<input
								class="field h-7 flex-1"
								bind:value={rangeText}
								aria-label="Pages of {source.name} to replace them with"
								aria-invalid={error !== ''}
								data-replace-range
							/>
							<span class="shrink-0 text-fg-muted">of {available.toLocaleString()}</span>
						</label>
					{/if}
					{#if error}
						<p class="text-sm text-danger" role="alert">{error}</p>
					{/if}
					{#if busy && app.insertProgress}
						<p class="text-sm text-fg-muted" aria-live="polite">{stopping ? 'Stopping…' : 'Making the page…'}</p>
					{/if}
					<div class="flex justify-end gap-2">
						{#if busy && app.insertProgress}
							<button
								type="button"
								class="button"
								disabled={stopping}
								onclick={() => {
									stopping = true;
									void cancelMerge().catch(() => {});
								}}>Stop</button
							>
						{:else}
							<button type="button" class="button" disabled={busy} onclick={() => app.cancelInsert()}>Cancel</button>
						{/if}
						<button type="submit" class="button button-primary" disabled={busy}>Replace</button>
					</div>
				</form>
			{/if}
		</Dialog.Content>
	</Dialog.Portal>
</Dialog.Root>
