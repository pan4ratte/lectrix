<script lang="ts">
	// The bar under the view bar while a document's form is prepared (section 6.15): the
	// Select tool and a tool for each kind of field (a click picks it for one field, a
	// double-click keeps it), then what acts on the fields picked (align, center, space out,
	// match sizes, duplicate on other pages, copies in a grid, delete), how many fields there
	// are, and at the end Done, which goes back to filling in.
	import {
		AlignCenterHorizontal,
		AlignCenterVertical,
		AlignEndHorizontal,
		AlignEndVertical,
		AlignHorizontalDistributeCenter,
		AlignStartHorizontal,
		AlignStartVertical,
		AlignVerticalDistributeCenter,
		CalendarDays,
		CircleDot,
		Copy,
		Grid3x3,
		List,
		LockOpen,
		MousePointer2,
		RectangleHorizontal,
		Scaling,
		ScanSearch,
		Signature,
		SquareCheck,
		SquareChevronDown,
		TextCursorInput,
		Trash
	} from '@lucide/svelte';
	import { DropdownMenu } from 'bits-ui';
	import type { Component } from 'svelte';

	import { toolMark } from '#lib/features/annotations/toolMark.ts';
	import { unlockDocument } from '#lib/features/unprotect/actions.ts';
	import type { NewFieldKind } from '#lib/ipc/index.ts';
	import type { DocTab } from '#lib/stores/doc.svelte.ts';

	import { leavePrepare } from './mode.ts';
	import type { PrepareState } from './prepare.svelte.ts';
	import { FIELD_TOOLS, alignBoxes, centerBoxes, distributeBoxes, matchSizes, type AlignEdge, type Box } from './prepare.ts';

	let { tab, prepare }: { tab: DocTab; prepare: PrepareState } = $props();

	type Icon = Component<{ size?: number; 'aria-hidden'?: boolean | 'true' }>;
	const ICONS: Record<NewFieldKind, Icon> = {
		text: TextCursorInput,
		date: CalendarDays,
		checkbox: SquareCheck,
		radio: CircleDot,
		combo: SquareChevronDown,
		list: List,
		button: RectangleHorizontal,
		signature: Signature
	};

	const picked = $derived(prepare.selection.length);
	const usable = $derived(prepare.editable && picked > 0);
	/** Picked fields on one page: aligning and sizing work on a page's fields. */
	const onePage = $derived(new Set(prepare.selection.map((w) => w.page)).size === 1);
	const count = $derived(prepare.widgets.length === 1 ? '1 field' : `${prepare.widgets.length.toLocaleString()} fields`);

	function pick(kind: NewFieldKind | 'select', keep: boolean) {
		if (kind !== 'select' && prepare.refuse()) return;
		prepare.tool = kind;
		prepare.toolKept = keep;
		if (kind !== 'select') prepare.naming = null;
	}

	const anchor = () => prepare.boxOf(prepare.selection[0]!);

	function align(edge: AlignEdge) {
		const a = anchor();
		void prepare.arrange((boxes) => alignBoxes(boxes, edge, a), 'align');
	}

	function center(axis: 'x' | 'y' | 'both') {
		void prepare.arrange((boxes, page) => {
			const size = tab.pages[page];
			return size ? centerBoxes(boxes, axis, size.width, size.height) : boxes;
		}, 'center');
	}

	function distribute(axis: 'x' | 'y') {
		void prepare.arrange((boxes) => distributeBoxes(boxes, axis), 'distribute');
	}

	function match(which: 'width' | 'height' | 'both') {
		const a = anchor();
		void prepare.arrange((boxes: Box[]) => matchSizes(boxes, which, a), 'matchSize');
	}
</script>

{#snippet rule()}
	<span class="mx-1 h-5 w-px bg-line" aria-hidden="true"></span>
{/snippet}

{#snippet item(label: string, run: () => void, disabled: boolean, Icon: Icon)}
	<DropdownMenu.Item class="menu-item gap-2" {disabled} onSelect={run}>
		<Icon size={16} aria-hidden="true" />{label}
	</DropdownMenu.Item>
{/snippet}

<div
	class="flex min-h-[40px] shrink-0 flex-wrap items-center justify-center gap-x-1 gap-y-1 border-b border-line bg-chrome px-2 py-1 text-sm text-fg-muted"
	role="toolbar"
	aria-label="Prepare form"
	data-prepare-bar
>
	<span class="tool-group flex items-center gap-0.5" {@attach toolMark}>
		<span class="tool-mark" aria-hidden="true" hidden></span>
		<button
			type="button"
			class="icon-button tool-button"
			aria-pressed={prepare.tool === 'select'}
			aria-label="Select fields"
			data-tip="Select fields (Esc)"
			onclick={() => pick('select', false)}
		>
			<MousePointer2 size={18} aria-hidden="true" />
		</button>
		{#each FIELD_TOOLS as t (t.kind)}
			{@const Icon = ICONS[t.kind]}
			<button
				type="button"
				class="icon-button tool-button"
				aria-pressed={prepare.tool === t.kind}
				aria-label="Add {t.label.toLowerCase()}"
				data-tip="{t.label}: click or drag on a page (double-click to keep the tool)"
				aria-disabled={!prepare.editable}
				data-prepare-tool={t.kind}
				onclick={(event) => pick(t.kind, event.ctrlKey || event.metaKey)}
				ondblclick={() => pick(t.kind, true)}
			>
				<Icon size={18} aria-hidden="true" />
			</button>
		{/each}
	</span>
	{@render rule()}
	{#if prepare.finding}
		<span class="flex items-center gap-1 px-1 tabular-nums" role="status" data-prepare-finding>
			Finding fields… {prepare.finding.done.toLocaleString()} of {prepare.finding.total.toLocaleString()} pages
		</span>
		<button type="button" class="button h-[28px]" onclick={() => prepare.stopFinding()}>Stop</button>
	{:else}
		<button
			type="button"
			class="bar-button"
			aria-label="Find fields"
			data-tip="Find the fields the pages’ lines, boxes and labels ask for, and add them"
			aria-disabled={!prepare.editable}
			onclick={() => void prepare.find()}
			data-prepare-find
		>
			<ScanSearch size={16} aria-hidden="true" />Find fields
		</button>
	{/if}
	{@render rule()}
	<DropdownMenu.Root>
		<DropdownMenu.Trigger class="bar-button" disabled={!usable} aria-label="Align fields" data-tip="Align the fields picked on the first picked">
			<AlignStartVertical size={16} aria-hidden="true" />Align
		</DropdownMenu.Trigger>
		<DropdownMenu.Portal>
			<DropdownMenu.Content class="menu-content" sideOffset={4}>
				{@render item('Left', () => align('left'), picked < 2, AlignStartVertical)}
				{@render item('Center across', () => align('centerX'), picked < 2, AlignCenterVertical)}
				{@render item('Right', () => align('right'), picked < 2, AlignEndVertical)}
				<DropdownMenu.Separator class="menu-separator" />
				{@render item('Top', () => align('top'), picked < 2, AlignStartHorizontal)}
				{@render item('Center down', () => align('centerY'), picked < 2, AlignCenterHorizontal)}
				{@render item('Bottom', () => align('bottom'), picked < 2, AlignEndHorizontal)}
				<DropdownMenu.Separator class="menu-separator" />
				{@render item('Center on page across', () => center('x'), !onePage, AlignCenterVertical)}
				{@render item('Center on page down', () => center('y'), !onePage, AlignCenterHorizontal)}
				{@render item('Center on page', () => center('both'), !onePage, Scaling)}
				<DropdownMenu.Separator class="menu-separator" />
				{@render item('Space evenly across', () => distribute('x'), picked < 3, AlignHorizontalDistributeCenter)}
				{@render item('Space evenly down', () => distribute('y'), picked < 3, AlignVerticalDistributeCenter)}
			</DropdownMenu.Content>
		</DropdownMenu.Portal>
	</DropdownMenu.Root>
	<DropdownMenu.Root>
		<DropdownMenu.Trigger class="bar-button" disabled={!usable || picked < 2} aria-label="Match sizes" data-tip="Give the fields picked the size of the first picked">
			<Scaling size={16} aria-hidden="true" />Size
		</DropdownMenu.Trigger>
		<DropdownMenu.Portal>
			<DropdownMenu.Content class="menu-content" sideOffset={4}>
				{@render item('Same width', () => match('width'), false, AlignHorizontalDistributeCenter)}
				{@render item('Same height', () => match('height'), false, AlignVerticalDistributeCenter)}
				{@render item('Same size', () => match('both'), false, Scaling)}
			</DropdownMenu.Content>
		</DropdownMenu.Portal>
	</DropdownMenu.Root>
	{@render rule()}
	<button
		type="button"
		class="icon-button"
		aria-label="Duplicate on other pages"
		data-tip="Put this field on other pages too, as the same field"
		disabled={!prepare.editable || prepare.selectedFields.size !== 1 || tab.pageCount < 2}
		onclick={() => (prepare.dialog = 'duplicate')}
		data-prepare-duplicate
	>
		<Copy size={16} aria-hidden="true" />
	</button>
	<button
		type="button"
		class="icon-button"
		aria-label="Create multiple copies"
		data-tip="Copies of this field in rows and columns"
		disabled={!prepare.editable || picked !== 1}
		onclick={() => (prepare.dialog = 'copies')}
		data-prepare-copies
	>
		<Grid3x3 size={16} aria-hidden="true" />
	</button>
	<button
		type="button"
		class="icon-button"
		aria-label="Delete fields picked"
		data-tip="Delete (Del)"
		disabled={!usable}
		onclick={() => void prepare.remove()}
	>
		<Trash size={16} aria-hidden="true" />
	</button>
	{@render rule()}
	<span class="px-1 tabular-nums" aria-live="polite" data-prepare-count>
		{#if picked > 0}{picked.toLocaleString()} of {prepare.widgets.length.toLocaleString()} picked{:else}{count}{/if}
	</span>
	{#if !prepare.editable && !tab.readOnly}
		{@render rule()}
		<span role="note">Its security settings don’t allow changes.</span>
		<button type="button" class="button h-[28px] gap-1" onclick={() => void unlockDocument(tab)}>
			<LockOpen size={16} aria-hidden="true" />Unlock…
		</button>
	{/if}
	{@render rule()}
	<button type="button" class="button button-primary h-[28px]" data-tip="Back to filling in (Esc)" onclick={() => leavePrepare(tab)}>
		Done
	</button>
</div>
