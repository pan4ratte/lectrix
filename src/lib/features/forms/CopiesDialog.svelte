<script lang="ts">
	// Prepare form's "Create multiple copies" (section 6.15): copies of the field picked in rows
	// and columns on its page, each a field of its own with the next free name and the
	// field's properties (a radio button's copies are buttons of its group). One undo step.
	import { Dialog } from 'bits-ui';
	import { untrack } from 'svelte';

	import type { DocTab } from '#lib/stores/doc.svelte.ts';

	import type { PrepareState } from './prepare.svelte.ts';
	import { fitsOnPage, gridBoxes, wholeNumber, type Box } from './prepare.ts';

	let { tab, prepare }: { tab: DocTab; prepare: PrepareState } = $props();

	/** Most copies across or down. */
	const MAX = 40;

	const w = $derived(prepare.selection[0] ?? null);
	let rows = $state('2');
	let columns = $state('1');
	let gapX = $state('4');
	let gapY = $state('4');
	let error = $state('');

	$effect(() => {
		if (prepare.dialog !== 'copies') return;
		untrack(() => {
			rows = '2';
			columns = '1';
			gapX = '4';
			gapY = '4';
			error = '';
		});
	});

	function submit(event: SubmitEvent) {
		event.preventDefault();
		if (!w) return;
		const r = wholeNumber(rows, 1);
		const c = wholeNumber(columns, 1);
		const gx = wholeNumber(gapX, 0);
		const gy = wholeNumber(gapY, 0);
		if (r === null || c === null || r > MAX || c > MAX) {
			error = `Enter rows and columns from 1 to ${MAX}.`;
			return;
		}
		if (gx === null || gy === null) {
			error = 'Enter the gaps as whole points, 0 or more.';
			return;
		}
		if (r * c < 2) {
			error = 'Ask for more than one row or column.';
			return;
		}
		const size = tab.pages[w.page];
		const boxes = gridBoxes(w.rect as Box, r, c, gx, gy).map((g) => g.box);
		if (size && !fitsOnPage(boxes, size.width, size.height)) {
			error = 'So many copies don’t fit on the page. Ask for fewer, or smaller gaps.';
			return;
		}
		prepare.dialog = null;
		void prepare.copies(r, c, gx, gy);
	}
</script>

{#snippet number(label: string, get: () => string, set: (v: string) => void)}
	<label class="flex items-center justify-between gap-3 text-sm">
		{label}
		<input class="field h-7 w-20 tabular-nums" inputmode="numeric" value={get()} oninput={(e) => set(e.currentTarget.value)} />
	</label>
{/snippet}

<Dialog.Root
	open={prepare.dialog === 'copies'}
	onOpenChange={(open) => {
		if (!open) prepare.dialog = null;
	}}
>
	<Dialog.Portal>
		<Dialog.Overlay class="dialog-overlay" />
		<Dialog.Content class="dialog-content w-[360px]" onCloseAutoFocus={() => tab.viewer?.focus()}>
			{#if w}
				<Dialog.Title class="truncate text-base font-semibold">Copies of {w.name}</Dialog.Title>
				<Dialog.Description class="mt-1 text-sm text-fg-muted">
					In rows and columns from where it is, each a field of its own.
				</Dialog.Description>
				<form class="mt-4 flex flex-col gap-3" onsubmit={submit}>
					{@render number('Rows, down', () => rows, (v) => (rows = v))}
					{@render number('Columns, across', () => columns, (v) => (columns = v))}
					{@render number('Gap between rows, points', () => gapY, (v) => (gapY = v))}
					{@render number('Gap between columns, points', () => gapX, (v) => (gapX = v))}
					{#if error}
						<p class="text-sm text-danger" role="alert">{error}</p>
					{/if}
					<div class="mt-1 flex justify-end gap-2">
						<Dialog.Close class="button">Cancel</Dialog.Close>
						<button type="submit" class="button button-primary">Copy</button>
					</div>
				</form>
			{/if}
		</Dialog.Content>
	</Dialog.Portal>
</Dialog.Root>
