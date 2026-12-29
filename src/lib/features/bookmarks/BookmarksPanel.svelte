<script lang="ts">
	// Bookmarks panel (section 6.2): the outline as a tree. A click follows a bookmark; the
	// arrow keys move through the tree (ARIA tree pattern) and Enter follows; F2 or a
	// double-click renames; dragging or Alt+Shift+arrows reorder and nest; Del deletes.
	// Rows are virtualized: outlines can have thousands of bookmarks.
	//
	// Dragging uses pointer events: with Tauri's file drop enabled, the webview gets no
	// HTML5 drag-and-drop events.
	import { Bookmark, BookmarkPlus, ChevronRight, LockOpen, TriangleAlert } from '@lucide/svelte';
	import { ContextMenu } from 'bits-ui';
	import { onDestroy, tick } from 'svelte';
	import { MediaQuery } from 'svelte/reactivity';

	import { chain } from '#lib/components/chain.ts';
	import { ClickCounter } from '#lib/components/clicks.ts';
	import { fitField } from '#lib/components/fit.ts';
	import PanelEmpty from '#lib/components/PanelEmpty.svelte';
	import { stopUnlessShortcut } from '#lib/shortcuts.ts';
	import { unlockDocument } from '#lib/features/unprotect/actions.ts';
	import { app } from '#lib/stores/app.svelte.ts';
	import type { DocTab } from '#lib/stores/doc.svelte.ts';
	import { legibleOnPane } from '#lib/theme.ts';

	import {
		addBookmark,
		copyLink,
		deleteBookmark,
		goToBookmark,
		keyboardMoveBookmark,
		moveBookmark,
		renameBookmark,
		setDestinationHere,
		setOpen,
		startRename
	} from './actions.ts';
	import {
		describeTarget,
		dropPosition,
		dropZone,
		locate,
		rowIndexAt,
		rowTops,
		visibleRows,
		type DropZone,
		type Position,
		type Row
	} from './tree.ts';

	let { tab }: { tab: DocTab } = $props();

	const ROW = 28;
	const INDENT = 16;
	const DRAG_THRESHOLD = 4;

	let list: HTMLDivElement | undefined = $state();
	let scrollTop = $state(0);
	let viewportH = $state(0);

	const rows = $derived(visibleRows(tab.outline.items));
	const editable = $derived(tab.canEditBookmarks);

	// A title wraps onto as many lines as it needs, so rows differ in height: each row's is
	// measured as it is shown (one observer for them all, so a resize of the pane that rewraps
	// many titles is one change), and a row not shown yet counts as one line.
	const measured = new Map<number, number>();
	let measuredVersion = $state(0);
	const sizer = new ResizeObserver((entries) => {
		let changed = false;
		for (const entry of entries) {
			const el = entry.target as HTMLElement;
			const height = el.offsetHeight;
			const id = Number(el.dataset.row);
			if (height > 0 && measured.get(id) !== height) {
				measured.set(id, height);
				changed = true;
			}
		}
		if (changed) measuredVersion++;
	});
	onDestroy(() => sizer.disconnect());

	function sized(node: HTMLElement) {
		sizer.observe(node);
		return () => sizer.unobserve(node);
	}

	const tops = $derived.by(() => {
		void measuredVersion;
		return rowTops(rows.map((r) => measured.get(r.bookmark.id) ?? ROW));
	});
	const slice = $derived.by(() => {
		if (rows.length === 0) return [];
		const first = Math.max(0, rowIndexAt(tops, scrollTop) - 8);
		const last = Math.min(rows.length, rowIndexAt(tops, scrollTop + viewportH) + 9);
		return rows.slice(first, last).map((row, i) => ({ row, top: tops[first + i]! }));
	});
	const selectedIndex = $derived(rows.findIndex((r) => r.bookmark.id === tab.selectedBookmark));

	// A bookmark's own colour is its title's (section 6.2), moved toward the text colour as
	// far as 4.5:1 on the pane needs: a black title in the dark theme, a yellow one in the light.
	const systemDark = new MediaQuery('(prefers-color-scheme: dark)');
	const dark = $derived(
		app.settings?.appearance === 'dark' || (app.settings?.appearance !== 'light' && systemDark.current)
	);

	function titleColor(color: string | null): string | undefined {
		return color && /^#[0-9a-f]{6}$/i.test(color) ? legibleOnPane(color, dark, 4.5) : undefined;
	}

	function ensureVisible(index: number) {
		if (!list || index < 0 || index >= rows.length) return;
		const top = tops[index]!;
		const bottom = tops[index + 1]!;
		if (top < list.scrollTop) list.scrollTop = top;
		else if (bottom > list.scrollTop + viewportH) list.scrollTop = Math.min(top, bottom - viewportH);
	}

	// Keep the selected bookmark in view (it may be selected from outside: Ctrl+B, moves).
	$effect(() => {
		const index = selectedIndex;
		void tick().then(() => ensureVisible(index));
	});

	function select(index: number) {
		const row = rows[Math.max(0, Math.min(rows.length - 1, index))];
		if (!row) return;
		tab.selectedBookmark = row.bookmark.id;
	}

	function focusList() {
		list?.focus({ preventScroll: true });
	}

	// ----- keyboard -----

	function onKeyDown(event: KeyboardEvent) {
		if (event.target instanceof HTMLTextAreaElement) return;
		if (drag && event.key === 'Escape') {
			cancelDrag();
			event.preventDefault();
			return;
		}
		const row = rows[selectedIndex];
		let handled = true;
		if (event.altKey && event.shiftKey && row) {
			const moves: Record<string, 'up' | 'down' | 'in' | 'out'> = {
				ArrowUp: 'up',
				ArrowDown: 'down',
				ArrowRight: 'in',
				ArrowLeft: 'out'
			};
			const move = moves[event.key];
			if (move) void keyboardMoveBookmark(tab, row.bookmark.id, move);
			else handled = false;
		} else if (event.altKey || event.ctrlKey || event.metaKey) {
			handled = false;
		} else {
			switch (event.key) {
				case 'ArrowDown':
					select(selectedIndex < 0 ? 0 : selectedIndex + 1);
					break;
				case 'ArrowUp':
					select(selectedIndex < 0 ? 0 : selectedIndex - 1);
					break;
				case 'Home':
					select(0);
					break;
				case 'End':
					select(rows.length - 1);
					break;
				case 'ArrowRight':
					if (!row) select(0);
					else if (row.bookmark.children.length && !row.bookmark.open) setOpen(tab, row.bookmark, true);
					else if (row.bookmark.open) select(selectedIndex + 1);
					break;
				case 'ArrowLeft':
					if (!row) select(0);
					else if (row.bookmark.open) setOpen(tab, row.bookmark, false);
					else if (row.parent !== null) tab.selectedBookmark = row.parent;
					break;
				case 'Enter':
				case ' ':
					if (row) goToBookmark(tab, row.bookmark.id);
					break;
				case 'F2':
					if (row) startRename(tab, row.bookmark.id);
					break;
				case 'Delete':
					if (row) void deleteBookmark(tab, row.bookmark.id).then(focusList);
					break;
				default:
					handled = false;
			}
		}
		if (handled) {
			event.preventDefault();
			// Keep Alt+arrows and the like from reaching the window's shortcuts.
			event.stopPropagation();
		}
	}

	// ----- pointer: click, toggle, drag -----

	let press: { id: number; x: number; y: number } | null = null;
	let drag = $state<{
		id: number;
		title: string;
		x: number;
		y: number;
		drop: { top: number; depth: number; zone: DropZone; to: Position; rowId: number } | null;
	} | null>(null);
	let autoScroll = 0;
	let lastPointer = { x: 0, y: 0 };

	function rowAt(clientY: number): { row: Row; index: number; offset: number; height: number } | null {
		if (!list) return null;
		const y = clientY - list.getBoundingClientRect().top + list.scrollTop;
		if (y < 0 || y >= tops[rows.length]!) return null;
		const index = rowIndexAt(tops, y);
		const row = rows[index];
		return row ? { row, index, offset: y - tops[index]!, height: tops[index + 1]! - tops[index]! } : null;
	}

	const clickCounter = new ClickCounter();

	function onPointerDown(event: PointerEvent) {
		if (event.button !== 0 || !list) return;
		const target = event.target as HTMLElement;
		if (target.closest('textarea')) return;
		const rowEl = target.closest<HTMLElement>('[data-row]');
		if (!rowEl) return;
		const id = Number(rowEl.dataset.row);
		event.preventDefault();
		focusList();
		if (target.closest('[data-toggle]')) {
			const found = locate(tab.outline.items, id);
			if (found) setOpen(tab, found.bookmark, !found.bookmark.open);
			return;
		}
		if (clickCounter.count(event) === 2) {
			startRename(tab, id);
			return;
		}
		press = { id, x: event.clientX, y: event.clientY };
		list.setPointerCapture(event.pointerId);
	}

	function onPointerMove(event: PointerEvent) {
		lastPointer = { x: event.clientX, y: event.clientY };
		if (!press) return;
		if (!drag) {
			const moved = Math.hypot(event.clientX - press.x, event.clientY - press.y) > DRAG_THRESHOLD;
			if (!moved || !editable || tab.renamingBookmark !== null) return;
			const found = locate(tab.outline.items, press.id);
			if (!found) return;
			drag = { id: press.id, title: found.bookmark.title, x: event.clientX, y: event.clientY, drop: null };
			autoScroll = requestAnimationFrame(autoScrollStep);
		}
		updateDrop(event.clientX, event.clientY);
	}

	function updateDrop(clientX: number, clientY: number) {
		if (!drag) return;
		drag.x = clientX;
		drag.y = clientY;
		const hit = rowAt(clientY);
		if (!hit) {
			drag.drop = null;
			return;
		}
		const zone = dropZone(hit.offset, hit.height);
		const to = dropPosition(tab.outline.items, drag.id, hit.row, zone);
		if (!to) {
			drag.drop = null;
			return;
		}
		const intoOpen = zone === 'after' && hit.row.bookmark.open && hit.row.bookmark.children.length > 0;
		drag.drop = {
			top: zone === 'before' ? tops[hit.index]! : tops[hit.index + 1]!,
			depth: hit.row.depth + (intoOpen ? 1 : 0),
			zone,
			to,
			rowId: hit.row.bookmark.id
		};
	}

	/** Scrolls while a bookmark is dragged near the top or bottom edge. */
	function autoScrollStep() {
		if (!drag || !list) return;
		const rect = list.getBoundingClientRect();
		const edge = 24;
		let dy = 0;
		if (lastPointer.y < rect.top + edge) dy = -Math.min(16, rect.top + edge - lastPointer.y);
		else if (lastPointer.y > rect.bottom - edge) dy = Math.min(16, lastPointer.y - (rect.bottom - edge));
		if (dy !== 0) {
			list.scrollTop += dy;
			updateDrop(lastPointer.x, lastPointer.y);
		}
		autoScroll = requestAnimationFrame(autoScrollStep);
	}

	function endPress(event: PointerEvent) {
		if (list?.hasPointerCapture(event.pointerId)) list.releasePointerCapture(event.pointerId);
		cancelAnimationFrame(autoScroll);
		press = null;
	}

	function onPointerUp(event: PointerEvent) {
		const pressed = press;
		const dragged = drag;
		endPress(event);
		drag = null;
		if (dragged) {
			if (dragged.drop) void moveBookmark(tab, dragged.id, dragged.drop.to);
		} else if (pressed) {
			tab.selectedBookmark = pressed.id;
			goToBookmark(tab, pressed.id);
		}
	}

	function cancelDrag() {
		drag = null;
		press = null;
		cancelAnimationFrame(autoScroll);
	}

	// ----- rename -----

	function focusSelect(node: HTMLTextAreaElement) {
		node.focus();
		node.select();
	}

	function onRenameKey(event: KeyboardEvent, id: number) {
		stopUnlessShortcut(event);
		if (event.key === 'Enter') {
			event.preventDefault();
			void renameBookmark(tab, id, (event.currentTarget as HTMLTextAreaElement).value);
			focusList();
		} else if (event.key === 'Escape') {
			event.preventDefault();
			tab.renamingBookmark = null;
			focusList();
		}
	}

	function onRenameBlur(event: FocusEvent, id: number) {
		if (tab.renamingBookmark === id) void renameBookmark(tab, id, (event.currentTarget as HTMLTextAreaElement).value);
	}

	// ----- context menu -----

	const menuBookmark = $derived(selectedIndex >= 0 ? rows[selectedIndex]!.bookmark : null);

	function onContextMenu(event: MouseEvent) {
		const hit = rowAt(event.clientY);
		if (hit) tab.selectedBookmark = hit.row.bookmark.id;
	}

	function keepRenameFocus(event: Event) {
		if (tab.renamingBookmark === null) return;
		event.preventDefault();
		const field = list?.querySelector<HTMLTextAreaElement>('.tree-rename');
		if (field && document.activeElement !== field) focusSelect(field);
	}

	function onScroll() {
		if (list) scrollTop = list.scrollTop;
	}
</script>

<div class="flex h-full min-h-0 flex-col">
	<div class="flex shrink-0 items-center gap-1 border-b border-line px-2 py-[6px]">
		<h2 class="flex-1 px-1 text-xs font-semibold tracking-wide text-fg-muted uppercase">Bookmarks</h2>
		<button
			type="button"
			class="icon-button"
			aria-label={app.hint('Add bookmark', 'addBookmark')}
			data-tip={app.hint('Add bookmark', 'addBookmark')}
			disabled={!editable}
			onclick={() => void addBookmark(tab)}
		>
			<BookmarkPlus size={16} aria-hidden="true" />
		</button>
	</div>

	{#if tab.outline.damaged}
		<p class="mx-2 mb-2 flex gap-2 rounded-control bg-danger-bg p-2 text-xs" role="note">
			<TriangleAlert size={14} class="mt-0.5 shrink-0" aria-hidden="true" />
			These bookmarks are damaged. Lectrix shows them as far as it can, but can’t change them.
		</p>
	{/if}

	{#snippet addAction()}
		<button type="button" class="button h-7 gap-1 text-xs" onclick={() => void addBookmark(tab)}>
			<BookmarkPlus size={14} aria-hidden="true" />Add bookmark
			{#if app.shortcut('addBookmark')}<kbd class="keycap">{app.shortcut('addBookmark')}</kbd>{/if}
		</button>
	{/snippet}

	{#snippet unlockAction()}
		<button type="button" class="button h-7 gap-1 text-xs" onclick={() => void unlockDocument(tab)}>
			<LockOpen size={14} aria-hidden="true" />Unlock…
		</button>
	{/snippet}

	{#if rows.length === 0}
		<!-- A damaged outline's banner above says why nothing can be added. A document whose
		     security settings refuse bookmarks offers to unlock it (section 6.8). -->
		<PanelEmpty
			icon={Bookmark}
			heading="No bookmarks"
			action={editable ? addAction : !tab.readOnly && !tab.flags.canAssemble ? unlockAction : undefined}
		>
			{#if tab.readOnly}
				This document is open for reading only.
			{:else if !tab.flags.canAssemble}
				This document’s security settings don’t allow adding bookmarks.
			{:else if !tab.outline.damaged}
				Mark the pages you return to, and jump to them from here.
			{/if}
		</PanelEmpty>
	{:else}
		<ContextMenu.Root>
			<ContextMenu.Trigger>
				{#snippet child({ props })}
					<div
						{...props}
						bind:this={list}
						bind:clientHeight={viewportH}
						class="tree relative min-h-0 flex-1 overflow-x-hidden overflow-y-auto px-1 outline-none"
						role="tree"
						aria-label="Bookmarks"
						tabindex="0"
						aria-activedescendant={tab.selectedBookmark !== null && selectedIndex >= 0
							? `bookmark-${tab.selectedBookmark}`
							: undefined}
						onscroll={onScroll}
						onkeydown={onKeyDown}
						onpointerdown={chain(props, 'onpointerdown', onPointerDown)}
						onpointermove={chain(props, 'onpointermove', onPointerMove)}
						onpointerup={chain(props, 'onpointerup', onPointerUp)}
						onpointercancel={chain(props, 'onpointercancel', (e: PointerEvent) => {
							endPress(e);
							cancelDrag();
						})}
						oncontextmenu={chain(props, 'oncontextmenu', onContextMenu)}
					>
						<div class="relative" style:height="{tops[rows.length]}px">
							{#each slice as { row, top } (row.bookmark.id)}
								{@const b = row.bookmark}
								<div
									id="bookmark-{b.id}"
									data-row={b.id}
									class="tree-row"
									class:tree-drop-inside={drag?.drop?.zone === 'inside' && drag.drop.rowId === b.id}
									class:opacity-50={drag?.id === b.id}
									style:top="{top}px"
									style:padding-left="{row.depth * INDENT + 4}px"
									role="treeitem"
									aria-level={row.depth + 1}
									aria-setsize={row.siblings}
									aria-posinset={row.index + 1}
									aria-expanded={b.children.length ? b.open : undefined}
									aria-selected={tab.selectedBookmark === b.id}
									data-tip="{b.title}&#10;{describeTarget(b.target, tab.labels)}"
									{@attach sized}
								>
									{#if b.children.length}
										<span data-toggle class="tree-toggle" class:rotate-90={b.open} aria-hidden="true">
											<ChevronRight size={14} />
										</span>
									{:else}
										<span class="w-5 shrink-0" aria-hidden="true"></span>
									{/if}
									{#if tab.renamingBookmark === b.id}
										<!-- Wrapped as the title is, so its lines stay where they are; Enter
										     ends the edit, and a line break pasted in becomes a space. -->
										<textarea
											class="tree-rename"
											class:font-semibold={b.bold}
											class:italic={b.italic}
											rows="1"
											value={b.title}
											aria-label="Bookmark title"
											use:focusSelect
											onkeydown={(e) => onRenameKey(e, b.id)}
											onblur={(e) => onRenameBlur(e, b.id)}
											{@attach fitField()}
										></textarea>
									{:else}
										<span
											class="tree-title"
											class:font-semibold={b.bold}
											class:italic={b.italic}
											style:color={titleColor(b.color)}>{b.title || '(untitled)'}</span
										>
									{/if}
								</div>
							{/each}
							{#if drag?.drop && drag.drop.zone !== 'inside'}
								<div
									class="tree-drop-line"
									style:top="{drag.drop.top - 1}px"
									style:left="{drag.drop.depth * INDENT + 8}px"
									aria-hidden="true"
								></div>
							{/if}
						</div>
					</div>
				{/snippet}
			</ContextMenu.Trigger>
			<ContextMenu.Portal>
				<!-- Rename's field keeps the focus it takes, rather than the menu handing it back
				     to the tree, whose taking it would end the rename at once (the field's blur). -->
				<ContextMenu.Content class="menu-content" onCloseAutoFocus={keepRenameFocus}>
					{#if menuBookmark}
						{@const b = menuBookmark}
						<ContextMenu.Item class="menu-item" onSelect={() => goToBookmark(tab, b.id)}>
							Go to bookmark<span class="menu-shortcut">Enter</span>
						</ContextMenu.Item>
						{#if b.target.kind === 'uri'}
							{@const uri = b.target.uri}
							<ContextMenu.Item class="menu-item" onSelect={() => void copyLink(uri)}>Copy link</ContextMenu.Item>
						{/if}
						<ContextMenu.Item class="menu-item" onSelect={() => (app.inspectorOpen = true)}>
							Properties
						</ContextMenu.Item>
						<ContextMenu.Separator class="menu-separator" />
						<ContextMenu.Item class="menu-item" disabled={!editable} onSelect={() => startRename(tab, b.id)}>
							Rename<span class="menu-shortcut">F2</span>
						</ContextMenu.Item>
						<ContextMenu.Item
							class="menu-item"
							disabled={!editable}
							onSelect={() => void setDestinationHere(tab, b.id)}
						>
							Set destination to current view
						</ContextMenu.Item>
						<ContextMenu.Separator class="menu-separator" />
						<ContextMenu.Item
							class="menu-item"
							disabled={!editable}
							onSelect={() => void keyboardMoveBookmark(tab, b.id, 'up')}
						>
							Move up<span class="menu-shortcut">Alt+Shift+Up</span>
						</ContextMenu.Item>
						<ContextMenu.Item
							class="menu-item"
							disabled={!editable}
							onSelect={() => void keyboardMoveBookmark(tab, b.id, 'down')}
						>
							Move down<span class="menu-shortcut">Alt+Shift+Down</span>
						</ContextMenu.Item>
						<ContextMenu.Item
							class="menu-item"
							disabled={!editable}
							onSelect={() => void keyboardMoveBookmark(tab, b.id, 'in')}
						>
							Nest under previous<span class="menu-shortcut">Alt+Shift+Right</span>
						</ContextMenu.Item>
						<ContextMenu.Item
							class="menu-item"
							disabled={!editable}
							onSelect={() => void keyboardMoveBookmark(tab, b.id, 'out')}
						>
							Move out one level<span class="menu-shortcut">Alt+Shift+Left</span>
						</ContextMenu.Item>
						<ContextMenu.Separator class="menu-separator" />
						<ContextMenu.Item class="menu-item" disabled={!editable} onSelect={() => void addBookmark(tab)}>
							Add bookmark after this<span class="menu-shortcut">{app.shortcut('addBookmark')}</span>
						</ContextMenu.Item>
						<ContextMenu.Item
							class="menu-item"
							disabled={!editable}
							onSelect={() => void deleteBookmark(tab, b.id)}
						>
							Delete<span class="menu-shortcut">Del</span>
						</ContextMenu.Item>
					{/if}
				</ContextMenu.Content>
			</ContextMenu.Portal>
		</ContextMenu.Root>
	{/if}
</div>

{#if drag}
	<div class="drag-ghost" style:left="{drag.x + 12}px" style:top="{drag.y + 8}px" aria-hidden="true">
		{drag.title}
	</div>
{/if}
