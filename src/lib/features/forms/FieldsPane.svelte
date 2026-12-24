<script lang="ts">
	// The Fields pane of Prepare form (section 6.15), at the right of the pages, which hides and
	// resizes as the side panes do: the
	// form's fields, page by page in Tab order (dragged, or moved with Alt+Shift+Up and Down,
	// to change it), by name as a tree of their dotted names, or those that calculate in the
	// calculation order (changed the same way); how Tab goes through them; and under the list
	// the properties of the fields picked. It also takes the mode's keys:
	// Delete, the arrows (Shift: 10 points), Ctrl+A, Ctrl+X and Ctrl+V; Ctrl+C is the Copy
	// command's.
	import { TextCursorInput } from '@lucide/svelte';
	import { tick, untrack } from 'svelte';

	import Dropdown from '#lib/components/Dropdown.svelte';
	import PanelEmpty from '#lib/components/PanelEmpty.svelte';
	import ToolPane from '#lib/components/ToolPane.svelte';
	import type { DesignWidget, TabOrder } from '#lib/ipc/index.ts';
	import { isTextInput } from '#lib/shortcuts.ts';
	import { app } from '#lib/stores/app.svelte.ts';
	import type { DocTab } from '#lib/stores/doc.svelte.ts';

	import CopiesDialog from './CopiesDialog.svelte';
	import DuplicateDialog from './DuplicateDialog.svelte';
	import FieldProperties from './FieldProperties.svelte';
	import type { PrepareState } from './prepare.svelte.ts';
	import { TAB_ORDERS, kindLabel, nameTree, widgetKey, type NameNode } from './prepare.ts';

	let { tab, prepare }: { tab: DocTab; prepare: PrepareState } = $props();

	const TABS = [{ id: 'fields', label: 'Fields', icon: TextCursorInput }];

	// The properties asked for while the pane is hidden: it opens, and then they take the focus.
	let seenFocus = untrack(() => prepare.propertiesFocus);
	$effect(() => {
		const asked = prepare.propertiesFocus;
		if (asked === seenFocus) return;
		seenFocus = asked;
		untrack(() => {
			if (app.toolPanes.fields.open) return;
			app.toolPanes.fields.open = true;
			void tick().then(() => prepare.focusProperties());
		});
	});

	const SORTS = [
		{ value: 'tab' as const, label: 'In Tab order' },
		{ value: 'name' as const, label: 'By name' },
		{ value: 'calc' as const, label: 'Calculation order' }
	];
	/** The list's rows can be dragged to another place (Tab order, calculation order). */
	const ordered = $derived(prepare.sort !== 'name' && prepare.editable);

	/** The rows of the list, in order: a page's heading, a group of names, or a widget. */
	type Row =
		| { kind: 'page'; key: string; page: number }
		| { kind: 'group'; key: string; node: NameNode; depth: number }
		| { kind: 'widget'; key: string; w: DesignWidget; depth: number; place: number };

	const rows = $derived.by((): Row[] => {
		const out: Row[] = [];
		if (prepare.sort === 'calc') {
			prepare.calcOrder.forEach((w, i) => out.push({ kind: 'widget', key: widgetKey(w), w, depth: 0, place: i + 1 }));
		} else if (prepare.sort === 'tab') {
			let page = -1;
			let place = 0;
			for (const w of prepare.widgets) {
				if (w.page !== page) {
					page = w.page;
					place = 0;
					out.push({ kind: 'page', key: `p${page}`, page });
				}
				out.push({ kind: 'widget', key: widgetKey(w), w, depth: 0, place: ++place });
			}
		} else {
			const walk = (nodes: NameNode[], depth: number) => {
				for (const node of nodes) {
					if (node.children.length) out.push({ kind: 'group', key: `g${node.name}`, node, depth });
					for (const w of node.widgets) out.push({ kind: 'widget', key: widgetKey(w), w, depth, place: 0 });
					walk(node.children, depth + 1);
				}
			};
			walk(nameTree(prepare.widgets), 0);
		}
		return out;
	});
	const widgetRows = $derived(rows.filter((r): r is Extract<Row, { kind: 'widget' }> => r.kind === 'widget'));

	let list: HTMLDivElement | undefined = $state();

	function show(w: DesignWidget) {
		tab.viewer?.reveal(w.page, w.rect, { smooth: true });
	}

	function clickRow(event: MouseEvent, w: DesignWidget) {
		prepare.pick(w, event.ctrlKey || event.shiftKey || event.metaKey);
		show(w);
	}

	function widgetsUnder(node: NameNode): DesignWidget[] {
		return [...node.widgets, ...node.children.flatMap(widgetsUnder)];
	}

	function onListKey(event: KeyboardEvent) {
		const first = prepare.selection[0];
		const at = first ? widgetRows.findIndex((r) => r.w === first) : -1;
		if ((event.key === 'ArrowUp' || event.key === 'ArrowDown') && event.altKey && event.shiftKey) {
			event.preventDefault();
			const step = event.key === 'ArrowUp' ? -1 : 1;
			if (first && prepare.sort === 'tab' && prepare.editable) void prepare.reorder(first, step);
			else if (first && prepare.sort === 'calc' && prepare.editable) void prepare.reorderCalc(first, step);
			return;
		}
		if (event.key === 'ArrowUp' || event.key === 'ArrowDown' || event.key === 'Home' || event.key === 'End') {
			event.preventDefault();
			event.stopPropagation();
			const last = widgetRows.length - 1;
			const next =
				event.key === 'Home' ? 0 : event.key === 'End' ? last : Math.max(0, Math.min(last, at + (event.key === 'ArrowUp' ? -1 : 1)));
			const row = widgetRows[next];
			if (row) {
				prepare.select([row.key]);
				show(row.w);
				list?.querySelector(`[data-row="${row.key}"]`)?.scrollIntoView({ block: 'nearest' });
			}
		} else if (event.key === 'Enter' && first) {
			event.preventDefault();
			prepare.focusProperties();
		}
	}

	// ----- dragging a row to another place in its page's Tab order, or in the calculation
	// order -----

	let dragged = $state<DesignWidget | null>(null);
	let dropBefore = $state<string | null>(null);

	function onDragStart(event: DragEvent, w: DesignWidget) {
		if (!ordered) {
			event.preventDefault();
			return;
		}
		dragged = w;
		event.dataTransfer?.setData('text/plain', w.name);
		if (event.dataTransfer) event.dataTransfer.effectAllowed = 'move';
	}

	function onDragOver(event: DragEvent, w: DesignWidget) {
		const calc = prepare.sort === 'calc';
		if (!dragged || (!calc && dragged.page !== w.page)) return;
		event.preventDefault();
		const r = (event.currentTarget as HTMLElement).getBoundingClientRect();
		const after = event.clientY > r.top + r.height / 2;
		const list = calc ? prepare.calcOrder : prepare.onPage(w.page);
		const i = list.indexOf(w) + (after ? 1 : 0);
		dropBefore = list[i] ? widgetKey(list[i]) : calc ? 'end' : `end${w.page}`;
	}

	function onDrop(event: DragEvent) {
		event.preventDefault();
		const w = dragged;
		const before = dropBefore;
		dragged = null;
		dropBefore = null;
		if (!w || before === null) return;
		const calc = prepare.sort === 'calc';
		const list = (calc ? prepare.calcOrder : prepare.onPage(w.page)).filter((g) => g !== w);
		const to = before.startsWith('end') ? list.length : list.findIndex((g) => widgetKey(g) === before);
		if (to >= 0) void (calc ? prepare.moveInCalcOrder(w, to) : prepare.moveInOrder(w, to));
	}

	// ----- the mode's keys -----

	/** Keys for the fields, wherever the focus is but in a box being typed in, a menu or a
	 * dialog: the arrows only while it is on the pages. */
	function onKey(event: KeyboardEvent) {
		if (event.defaultPrevented) return;
		const target = event.target as HTMLElement;
		if (isTextInput(target) || target.closest('[role=menu], [role=dialog], [role=alertdialog], [role=listbox]:not([data-fields-list])')) return;
		const onPages = target === document.body || target.closest('.viewer-scroll') !== null;
		const ctrl = event.ctrlKey || event.metaKey;
		const key = event.key.toLowerCase();
		let handled = true;
		if ((event.key === 'Delete' || event.key === 'Backspace') && !ctrl && prepare.selection.length) {
			if (prepare.editable) void prepare.remove();
		} else if (onPages && event.key.startsWith('Arrow') && !ctrl && !event.altKey && prepare.selection.length) {
			const step = event.shiftKey ? 10 : 1;
			const dx = event.key === 'ArrowLeft' ? -step : event.key === 'ArrowRight' ? step : 0;
			const dy = event.key === 'ArrowUp' ? -step : event.key === 'ArrowDown' ? step : 0;
			if (prepare.editable) void prepare.nudge(dx, dy);
		} else if (ctrl && !event.altKey && !event.shiftKey && key === 'a' && (onPages || target.closest('[data-fields-list]'))) {
			prepare.selectAll();
		} else if (ctrl && !event.altKey && !event.shiftKey && key === 'x' && prepare.selection.length) {
			if (prepare.editable) void prepare.cut();
		} else if (ctrl && !event.altKey && !event.shiftKey && key === 'v') {
			if (prepare.editable) void prepare.paste();
		} else {
			handled = false;
		}
		if (handled) {
			event.preventDefault();
			event.stopPropagation();
		}
	}
</script>

<svelte:window onkeydowncapture={onKey} />

<ToolPane pane="fields" side="right" label="Fields" tabs={TABS} active="fields">
	<div class="flex min-h-0 flex-[2] flex-col" data-fields-pane>
		<div class="mb-1 flex shrink-0 items-center gap-1 border-b border-line px-2 py-[6px]">
			<h2 class="flex-1 px-1 text-xs font-semibold tracking-wide text-fg-muted uppercase">Fields</h2>
			<Dropdown class="h-[28px] text-sm" label="List the fields" value={prepare.sort} options={SORTS} onchange={(v) => (prepare.sort = v)} />
		</div>
		<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
		<div
			bind:this={list}
			class={['fields-list min-h-0 flex-1 overflow-x-hidden overflow-y-auto px-1 pb-2', rows.length === 0 && 'flex flex-col']}
			role="listbox"
			aria-label="Fields"
			aria-multiselectable="true"
			tabindex="0"
			data-fields-list
			onkeydown={onListKey}
		>
			{#each rows as row (row.key)}
				{#if row.kind === 'page'}
					<div class="px-2 pt-2 pb-1 text-xs font-semibold text-fg-muted" role="presentation">
						Page {tab.labels?.[row.page] ?? row.page + 1}
					</div>
				{:else if row.kind === 'group'}
					<!-- svelte-ignore a11y_click_events_have_key_events -->
					<div
						class="fields-row text-fg-muted"
						style:padding-left="{8 + row.depth * 14}px"
						role="presentation"
						onclick={() => prepare.select(widgetsUnder(row.node).map(widgetKey))}
					>
						{row.node.part}
					</div>
				{:else}
					{@const w = row.w}
					<!-- svelte-ignore a11y_click_events_have_key_events -->
					<div
						class={['fields-row', dropBefore === row.key && 'fields-drop-line']}
						style:padding-left="{8 + row.depth * 14}px"
						role="option"
						tabindex="-1"
						aria-selected={prepare.isSelected(w)}
						draggable={ordered}
						data-row={row.key}
						onclick={(event) => clickRow(event, w)}
						ondblclick={() => prepare.focusProperties()}
						ondragstart={(event) => onDragStart(event, w)}
						ondragover={(event) => onDragOver(event, w)}
						ondrop={onDrop}
						ondragend={() => {
							dragged = null;
							dropBefore = null;
						}}
					>
						{#if row.place}
							<span class="w-5 shrink-0 text-right text-xs text-fg-muted tabular-nums">{row.place}</span>
						{/if}
						<span class="min-w-0 flex-1 truncate">{prepare.sort === 'name' ? w.name.split('.').at(-1) : w.name}</span>
						<span class="shrink-0 text-xs text-fg-muted">{kindLabel(w)}</span>
					</div>
				{/if}
			{:else}
				{#if prepare.sort === 'calc'}
					<PanelEmpty icon={TextCursorInput} heading="No calculations">Give a text field a calculation in its properties.</PanelEmpty>
				{:else}
					<PanelEmpty icon={TextCursorInput} heading="No fields yet">Pick a field tool in the bar, then click on a page.</PanelEmpty>
				{/if}
			{/each}
		</div>
		{#if prepare.sort === 'calc'}
			<p class="border-t border-line px-3 py-2 text-xs text-fg-muted">
				After every change, the fields calculate in this order. Drag a field, or press Alt+Shift+Up or Down, to move it.
			</p>
		{:else}
			<div class="flex items-center gap-2 border-t border-line px-3 py-2">
				<span class="text-sm">Tab order</span>
				<Dropdown
					class="h-7 flex-1 text-sm"
					label="Tab order"
					value={prepare.tabOrder}
					options={TAB_ORDERS}
					disabled={!prepare.editable || prepare.widgets.length === 0}
					onchange={(v: TabOrder) => void prepare.setTabOrder(v)}
				/>
			</div>
		{/if}
	</div>
	<div class="min-h-0 flex-[3] overflow-x-hidden overflow-y-auto border-t border-line">
		<FieldProperties {tab} {prepare} />
	</div>
</ToolPane>

<DuplicateDialog {tab} {prepare} />
<CopiesDialog {tab} {prepare} />
