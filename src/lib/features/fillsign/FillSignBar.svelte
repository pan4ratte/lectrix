<script lang="ts">
	// The bar under the view bar while a document is filled in and signed (section 6.15,
	// Fill & Sign): Select, then the tools that put text, today's date, a check mark, a cross,
	// a dot, a line and an oval on the pages (each stays picked until another is, or Esc),
	// Sign with the signature and the initials, then the colour, the font of text and the
	// size of the items picked (or of what comes next), the quarter turns, Delete, and at
	// the end Done, which goes back to reading. Add date has a menu of the forms it writes
	// the date in, in the same button. Smaller and Larger show what they change: text's
	// size, a stroke's width, or a mark's or signature's size.
	import {
		AArrowDown,
		AArrowUp,
		CalendarDays,
		Check,
		ChevronDown,
		Dot,
		Ellipse,
		Expand,
		LockOpen,
		Minus,
		MousePointer2,
		PenLine,
		RotateCcw,
		RotateCw,
		Shrink,
		Signature,
		Trash,
		Type,
		X
	} from '@lucide/svelte';
	import { DropdownMenu } from 'bits-ui';
	import type { Component } from 'svelte';

	import MenuCheck from '#lib/components/MenuCheck.svelte';
	import ColorPicker from '#lib/features/annotations/ColorPicker.svelte';
	import { toolMark } from '#lib/features/annotations/toolMark.ts';
	import { setFillSignDateFormat } from '#lib/features/settings/apply.ts';
	import { unlockDocument } from '#lib/features/unprotect/actions.ts';
	import type { DateFormat, SignatureSlot } from '#lib/ipc/index.ts';
	import { isTextInput } from '#lib/shortcuts.ts';
	import { app } from '#lib/stores/app.svelte.ts';
	import type { DocTab } from '#lib/stores/doc.svelte.ts';

	import { leaveFillSign } from './actions.ts';
	import { DATE_FORMATS, dateFormatLabel, sizeKind, type FillTool } from './fillsign.ts';
	import FontPicker from './FontPicker.svelte';
	import InkPreview from './InkPreview.svelte';
	import { signatures } from './signatures.svelte.ts';
	import type { FillSignState } from './state.svelte.ts';

	let { tab, fill }: { tab: DocTab; fill: FillSignState } = $props();

	type Icon = Component<{ size?: number; strokeWidth?: number; 'aria-hidden'?: boolean | 'true' }>;
	const TOOLS: readonly { tool: FillTool; label: string; tip: string; icon: Icon }[] = [
		{ tool: 'text', label: 'Add text', tip: 'Add text: click on a page and type', icon: Type },
		{ tool: 'date', label: 'Add date', tip: 'Add today’s date: click on a page', icon: CalendarDays },
		{ tool: 'check', label: 'Add check mark', tip: 'Check mark: click on a page', icon: Check },
		{ tool: 'cross', label: 'Add cross', tip: 'Cross: click on a page', icon: X },
		{ tool: 'dot', label: 'Add dot', tip: 'Dot: click on a page', icon: Dot },
		{ tool: 'line', label: 'Add line', tip: 'Line: click, or drag across, on a page', icon: Minus },
		{ tool: 'oval', label: 'Add oval', tip: 'Oval: click, or drag around, on a page', icon: Ellipse }
	];

	/** Smaller's and Larger's names, by what they change. */
	const SIZE_NAMES = {
		text: ['Smaller text', 'Larger text'],
		stroke: ['Thinner', 'Thicker'],
		scale: ['Smaller', 'Larger']
	} as const;

	const picked = $derived(fill.selection.length);
	const usable = $derived(fill.editable && picked > 0);
	const count = $derived(fill.items.length === 1 ? '1 item' : `${fill.items.length.toLocaleString()} items`);
	/** The colour shown: the one item picked, or what comes next. */
	const shownColor = $derived(picked === 1 && fill.selection[0]!.kind !== 'signature' ? fill.selection[0]!.color : fill.color);
	const signing = $derived(fill.tool === 'signature' || fill.tool === 'initials');
	const turnable = $derived(fill.editable && fill.selection.some((i) => i.turnable));
	const dateFormat = $derived<DateFormat>(app.settings?.fillSignDateFormat ?? 'short');
	/** What Smaller and Larger change. */
	const sizing = $derived(sizeKind(fill.editing !== null, fill.selection, fill.tool));
	const smaller = $derived(SIZE_NAMES[sizing][0]);
	const larger = $derived(SIZE_NAMES[sizing][1]);
	/** The text picked whose font can change (not text in boxes, which stays in Courier). */
	const fontText = $derived(fill.selection.filter((i) => i.kind === 'text' && i.text !== null && i.charSpacing === 0));
	/** The font shown: the text picked's ('' if it has several), the text typed's, or what
	 * comes next. */
	const shownFont = $derived.by(() => {
		if (fill.editing) return fill.editing.font;
		if (!fontText.length) return fill.font;
		const fonts = new Set(fontText.map((i) => i.font ?? 'Helvetica'));
		return fonts.size === 1 ? [...fonts][0]! : '';
	});
	/** Fonts apply: to the text typed or picked, or to text placed next with nothing picked. */
	const fontsApply = $derived(fill.editable && (fill.editing !== null || picked === 0 || fontText.length > 0));

	/** Add date's form chosen from its menu: stored, and the tool picked. */
	function chooseDateFormat(format: DateFormat) {
		void setFillSignDateFormat(format);
		pick('date');
	}

	function pick(tool: FillTool) {
		if (tool !== 'select' && fill.refuse()) return;
		fill.tool = tool;
	}

	/** Places the signature or initials: made first if there are none. */
	function sign(slot: SignatureSlot) {
		if (fill.refuse()) return;
		if (signatures.of(slot)) fill.tool = slot;
		else signatures.make(slot, () => (fill.tool = slot));
	}

	/** Keys for the items, wherever the focus is but in a box being typed in, a menu or a
	 * dialog: the arrows, Ctrl+A and Enter only while it is on the pages. */
	function onKey(event: KeyboardEvent) {
		if (event.defaultPrevented) return;
		const target = event.target as HTMLElement;
		if (isTextInput(target) || target.closest('[role=menu], [role=dialog], [role=alertdialog], [role=listbox]')) return;
		const onPages = target === document.body || target.closest('.viewer-scroll') !== null;
		const ctrl = event.ctrlKey || event.metaKey;
		let handled = true;
		if ((event.key === 'Delete' || event.key === 'Backspace') && !ctrl && fill.selection.length) {
			if (fill.editable) void fill.remove();
		} else if (onPages && event.key.startsWith('Arrow') && !ctrl && !event.altKey && fill.selection.length) {
			const step = event.shiftKey ? 10 : 1;
			const dx = event.key === 'ArrowLeft' ? -step : event.key === 'ArrowRight' ? step : 0;
			const dy = event.key === 'ArrowUp' ? -step : event.key === 'ArrowDown' ? step : 0;
			if (fill.editable) void fill.nudge(dx, dy);
		} else if (onPages && ctrl && !event.altKey && !event.shiftKey && event.key.toLowerCase() === 'a') {
			fill.selectAll();
		} else if (onPages && ctrl && !event.altKey && !event.shiftKey && event.key.toLowerCase() === 'x' && fill.selection.length) {
			if (fill.editable) void fill.cut();
		} else if (onPages && ctrl && !event.altKey && !event.shiftKey && event.key.toLowerCase() === 'v') {
			void fill.paste();
		} else if (onPages && event.key === 'Enter' && !ctrl && fill.selection.length === 1 && fill.selection[0]!.kind === 'text') {
			fill.editText(fill.selection[0]!);
		} else {
			handled = false;
		}
		if (handled) {
			event.preventDefault();
			event.stopPropagation();
		}
	}

	const SLOTS: readonly { slot: SignatureSlot; name: string; Name: string }[] = [
		{ slot: 'signature', name: 'signature', Name: 'Signature' },
		{ slot: 'initials', name: 'initials', Name: 'Initials' }
	];
</script>

<svelte:window onkeydowncapture={onKey} />

{#snippet rule()}
	<span class="mx-1 h-5 w-px bg-line" aria-hidden="true"></span>
{/snippet}

<!-- A stroke thinner or thicker: a slanted line, thin or thick, with a minus or a plus. -->
{#snippet strokeIcon(thicker: boolean)}
	<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-linecap="round" aria-hidden="true">
		<path d="M3 21 15 9" stroke-width={thicker ? 4.5 : 1.5} />
		<path d="M15 4.5h7" stroke-width="2" />
		{#if thicker}<path d="M18.5 1v7" stroke-width="2" />{/if}
	</svg>
{/snippet}

<div
	class="flex min-h-[40px] shrink-0 flex-wrap items-center justify-center gap-x-1 gap-y-1 border-b border-line bg-chrome px-2 py-1 text-sm text-fg-muted"
	role="toolbar"
	aria-label="Fill & Sign"
	data-fill-sign-bar
>
	<span class="tool-group flex items-center gap-0.5" {@attach toolMark}>
		<span class="tool-mark" aria-hidden="true" hidden></span>
		<button
			type="button"
			class="icon-button tool-button"
			aria-pressed={fill.tool === 'select'}
			aria-label="Select items"
			data-tip="Select, move and resize (Esc)"
			onclick={() => pick('select')}
			data-fill-tool="select"
		>
			<MousePointer2 size={18} aria-hidden="true" />
		</button>
		{#each TOOLS as t (t.tool)}
			<button
				type="button"
				class={['icon-button tool-button', t.tool === 'date' && 'tool-split-main']}
				aria-pressed={fill.tool === t.tool}
				aria-label={t.label}
				data-tip={t.tip}
				aria-disabled={!fill.editable}
				onclick={() => pick(t.tool)}
				data-fill-tool={t.tool}
			>
				<!-- Lucide's dot is a point: drawn wider, it is a dot to see. -->
				<t.icon size={18} strokeWidth={t.tool === 'dot' ? 6 : undefined} aria-hidden="true" />
			</button>
			{#if t.tool === 'date'}
				<DropdownMenu.Root>
					<!-- In the date button's own box, as the other half of one button. -->
					<DropdownMenu.Trigger class="tool-split-more" aria-label="Date format" data-tip="How Add date writes the date" data-fill-date-format>
						<ChevronDown size={12} aria-hidden="true" />
					</DropdownMenu.Trigger>
					<DropdownMenu.Portal>
						<DropdownMenu.Content class="menu-content" sideOffset={4}>
							<DropdownMenu.RadioGroup value={dateFormat} onValueChange={(v) => chooseDateFormat(v as DateFormat)}>
								{#each DATE_FORMATS as f (f)}
									<DropdownMenu.RadioItem class="menu-item" value={f} data-fill-date={f}>
										{#snippet children({ checked })}
											<MenuCheck {checked} />{dateFormatLabel(f)}
										{/snippet}
									</DropdownMenu.RadioItem>
								{/each}
							</DropdownMenu.RadioGroup>
						</DropdownMenu.Content>
					</DropdownMenu.Portal>
				</DropdownMenu.Root>
			{/if}
		{/each}
	</span>
	{@render rule()}
	<DropdownMenu.Root>
		<DropdownMenu.Trigger
			class="bar-button"
			aria-pressed={signing}
			aria-label="Sign"
			data-tip="Put your signature or initials on a page"
			data-fill-sign
		>
			<Signature size={16} aria-hidden="true" />Sign
		</DropdownMenu.Trigger>
		<DropdownMenu.Portal>
			<DropdownMenu.Content class="menu-content min-w-[220px]" sideOffset={4}>
				{#each SLOTS as s, i (s.slot)}
					{@const ink = signatures.of(s.slot)}
					{#if i > 0}<DropdownMenu.Separator class="menu-separator" />{/if}
					{#if ink}
						<DropdownMenu.Item
							class="menu-item h-auto py-1.5"
							disabled={!fill.editable}
							onSelect={() => sign(s.slot)}
							aria-label="Place {s.name}"
							data-fill-place={s.slot}
						>
							<span class="flex h-[32px] max-w-[200px] items-center overflow-hidden text-fg">
								<InkPreview {ink} height={28} />
							</span>
						</DropdownMenu.Item>
						<DropdownMenu.Item class="menu-item gap-2" onSelect={() => signatures.make(s.slot, () => (fill.tool = s.slot))}>
							<PenLine size={16} aria-hidden="true" />Change {s.name}…
						</DropdownMenu.Item>
						<DropdownMenu.Item class="menu-item gap-2" onSelect={() => void signatures.clear(s.slot)} data-fill-forget={s.slot}>
							<Trash size={16} aria-hidden="true" />Remove {s.name}
						</DropdownMenu.Item>
					{:else}
						<DropdownMenu.Item class="menu-item gap-2" disabled={!fill.editable} onSelect={() => sign(s.slot)} data-fill-make={s.slot}>
							{#if s.slot === 'signature'}<Signature size={16} aria-hidden="true" />{:else}<PenLine size={16} aria-hidden="true" />{/if}
							Add {s.name}…
						</DropdownMenu.Item>
					{/if}
				{/each}
			</DropdownMenu.Content>
		</DropdownMenu.Portal>
	</DropdownMenu.Root>
	{@render rule()}
	<ColorPicker color={shownColor} opacity={null} label="Colour" oncolor={(c) => void fill.setColor(c)} />
	<FontPicker font={shownFont} recent={fill.recentFonts} disabled={!fontsApply} onfont={(f) => void fill.setFont(f)} />
	<button
		type="button"
		class="icon-button"
		aria-label={smaller}
		data-tip={smaller}
		disabled={!fill.editable}
		onclick={() => void fill.stepSize(-1)}
		data-fill-smaller
		data-fill-sizing={sizing}
	>
		{#if sizing === 'text'}
			<AArrowDown size={18} aria-hidden="true" />
		{:else if sizing === 'stroke'}
			{@render strokeIcon(false)}
		{:else}
			<Shrink size={18} aria-hidden="true" />
		{/if}
	</button>
	<button
		type="button"
		class="icon-button"
		aria-label={larger}
		data-tip={larger}
		disabled={!fill.editable}
		onclick={() => void fill.stepSize(1)}
		data-fill-larger
	>
		{#if sizing === 'text'}
			<AArrowUp size={18} aria-hidden="true" />
		{:else if sizing === 'stroke'}
			{@render strokeIcon(true)}
		{:else}
			<Expand size={18} aria-hidden="true" />
		{/if}
	</button>
	<button
		type="button"
		class="icon-button"
		aria-label="Rotate 90° counter-clockwise"
		data-tip="Rotate 90° counter-clockwise"
		disabled={!turnable}
		onclick={() => void fill.rotateBy(-90)}
		data-fill-rotate-ccw
	>
		<RotateCcw size={18} aria-hidden="true" />
	</button>
	<button
		type="button"
		class="icon-button"
		aria-label="Rotate 90° clockwise"
		data-tip="Rotate 90° clockwise (or drag the round handle)"
		disabled={!turnable}
		onclick={() => void fill.rotateBy(90)}
		data-fill-rotate
	>
		<RotateCw size={18} aria-hidden="true" />
	</button>
	<button type="button" class="icon-button" aria-label="Delete items picked" data-tip="Delete (Del)" disabled={!usable} onclick={() => void fill.remove()}>
		<Trash size={16} aria-hidden="true" />
	</button>
	{@render rule()}
	<span class="px-1 tabular-nums" aria-live="polite" data-fill-count>
		{#if picked > 0}{picked.toLocaleString()} of {fill.items.length.toLocaleString()} picked{:else}{count}{/if}
	</span>
	{#if !fill.editable && !tab.readOnly}
		{@render rule()}
		<span role="note">Its security settings don’t allow changes.</span>
		<button type="button" class="button h-[28px] gap-1" onclick={() => void unlockDocument(tab)}>
			<LockOpen size={16} aria-hidden="true" />Unlock…
		</button>
	{/if}
	{@render rule()}
	<button type="button" class="button button-primary h-[28px]" data-tip="Back to reading (Esc)" onclick={() => void leaveFillSign(tab)}>
		Done
	</button>
</div>
