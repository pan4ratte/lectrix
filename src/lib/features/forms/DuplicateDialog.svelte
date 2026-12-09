<script lang="ts">
	// Prepare form's "Duplicate on other pages" (section 6.15): the field picked put on other
	// pages too, where it is on its own page, as more places of the same field, which show
	// the same value (Acrobat's Duplicate across pages: a running header's date, initials on
	// every page). One undo step.
	import { Dialog } from 'bits-ui';
	import { untrack } from 'svelte';

	import { parsePageRanges } from '#lib/features/viewer/ranges.ts';
	import type { DocTab } from '#lib/stores/doc.svelte.ts';

	import type { PrepareState } from './prepare.svelte.ts';

	let { tab, prepare }: { tab: DocTab; prepare: PrepareState } = $props();

	const w = $derived(prepare.selection[0] ?? null);
	let which = $state<'all' | 'range'>('all');
	let rangeText = $state('');
	let error = $state('');

	$effect(() => {
		if (prepare.dialog !== 'duplicate') return;
		untrack(() => {
			which = 'all';
			rangeText = '';
			error = '';
		});
	});

	function submit(event: SubmitEvent) {
		event.preventDefault();
		if (!w) return;
		let pages: number[];
		if (which === 'all') {
			pages = Array.from({ length: tab.pageCount }, (_, i) => i);
		} else {
			const parsed = parsePageRanges(rangeText, tab.pageCount);
			if (!parsed?.length) {
				error = `Enter pages between 1 and ${tab.pageCount}, for example 2-5, 8.`;
				return;
			}
			pages = parsed;
		}
		if (!pages.some((p) => p !== w.page)) {
			error = 'Pick pages other than the field’s own.';
			return;
		}
		prepare.dialog = null;
		void prepare.duplicate(pages);
	}
</script>

<Dialog.Root
	open={prepare.dialog === 'duplicate'}
	onOpenChange={(open) => {
		if (!open) prepare.dialog = null;
	}}
>
	<Dialog.Portal>
		<Dialog.Overlay class="dialog-overlay" />
		<Dialog.Content class="dialog-content w-[400px]" onCloseAutoFocus={() => tab.viewer?.focus()}>
			{#if w}
				<Dialog.Title class="truncate text-base font-semibold">Duplicate {w.name} on other pages</Dialog.Title>
				<Dialog.Description class="mt-1 text-sm text-fg-muted">
					It goes where it is on page {w.page + 1}, as the same field: whatever is filled in shows on every page.
				</Dialog.Description>
				<form class="mt-4 flex flex-col gap-4" onsubmit={submit}>
					<fieldset class="flex flex-col gap-2">
						<legend class="mb-1 text-sm font-medium">Pages</legend>
						<label class="flex items-center gap-2">
							<input type="radio" bind:group={which} value="all" />
							Every page
						</label>
						<label class="flex items-center gap-2">
							<input type="radio" bind:group={which} value="range" />
							Pages
							<input
								class="field h-7 flex-1"
								bind:value={rangeText}
								onfocus={() => (which = 'range')}
								placeholder="2-5, 8"
								aria-label="Pages to duplicate it on"
							/>
						</label>
					</fieldset>
					{#if error}
						<p class="text-sm text-danger" role="alert">{error}</p>
					{/if}
					<div class="flex justify-end gap-2">
						<Dialog.Close class="button">Cancel</Dialog.Close>
						<button type="submit" class="button button-primary">Duplicate</button>
					</div>
				</form>
			{/if}
		</Dialog.Content>
	</Dialog.Portal>
</Dialog.Root>
