<script lang="ts">
	// The files of the Combine view (section 6.4) and the Create view (section 6.16), in the
	// order they are listed: each with how many of its pages are in the result, and buttons
	// that put its removed pages back or leave it out. Files are selected as in Explorer: a
	// click selects one, Ctrl+click adds or removes one, Shift+click extends; what is done to
	// a selected file is done to all of them. Files are dragged up or down the list to another
	// place (Alt+Shift+Up/Down from the keyboard), and their pages go with them in the grid.
	import { ArchiveRestore, X } from '@lucide/svelte';
	import { tick } from 'svelte';

	import type { CombineState } from './combine.svelte.ts';
	import { rowGapAt } from './pages.ts';

	interface Props {
		combine: CombineState;
		/** Each file is marked with the colour its pages have in the grid (the Combine view). */
		colors: boolean;
	}

	let { combine, colors }: Props = $props();

	const DRAG_THRESHOLD = 6;

	let list: HTMLUListElement | undefined = $state();
	const movable = $derived(combine.sources.length > 1 && !combine.running);

	function pagesText(count: number, total: number) {
		if (count === total) return total === 1 ? '1 page' : `${total.toLocaleString()} pages`;
		if (count === 0) return 'Left out';
		return `${count.toLocaleString()} of ${total.toLocaleString()} pages`;
	}

	/** The files an action on file `id` is for: the selected ones, as listed, if it is one of
	 * them. */
	function targets(id: number): number[] {
		if (!combine.files.selectedSet.has(id)) return [id];
		return combine.sources.map((s) => s.id).filter((s) => combine.files.selectedSet.has(s));
	}

	function select(id: number, event: MouseEvent | KeyboardEvent) {
		combine.files.select(id, event.shiftKey ? 'range' : event.ctrlKey || event.metaKey ? 'toggle' : 'single');
	}

	function rows(): HTMLElement[] {
		return list ? [...list.querySelectorAll<HTMLElement>('[data-file]')] : [];
	}

	// ----- dragging a file to another place -----

	let press: { id: number; x: number; y: number } | null = null;
	/** The files being dragged: where the pointer is, the gap of the list it would go into,
	 * and where that gap is in the list's content (null where it would stay as it is). */
	let drag = $state<{ ids: number[]; name: string; x: number; y: number; gap: number; line: number | null } | null>(null);
	let autoScroll = 0;

	function onPointerDown(event: PointerEvent) {
		if (event.button !== 0 || !list) return;
		const target = event.target as HTMLElement;
		// A row's buttons are their own.
		if (target.closest('button')) return;
		const row = target.closest<HTMLElement>('[data-file]');
		if (!row) {
			// (Beside the files, not on the list's scrollbar.)
			if (event.offsetX < list.clientWidth) combine.files.setSelection([], null);
			return;
		}
		press = { id: Number(row.dataset.file), x: event.clientX, y: event.clientY };
		// (The list holds the pointer from here on, so the press would not focus the row.)
		row.focus({ preventScroll: true });
		list.setPointerCapture(event.pointerId);
	}

	function onPointerMove(event: PointerEvent) {
		if (!press || !movable) return;
		if (!drag) {
			if (Math.hypot(event.clientX - press.x, event.clientY - press.y) < DRAG_THRESHOLD) return;
			const source = combine.source(press.id);
			if (!source) return;
			// A file that isn't selected is dragged alone.
			if (!combine.files.selectedSet.has(source.id)) combine.files.select(source.id, 'single');
			const ids = targets(source.id);
			drag = { ids, name: ids.length > 1 ? `${ids.length.toLocaleString()} files` : source.name, x: event.clientX, y: event.clientY, gap: 0, line: null };
			autoScroll = requestAnimationFrame(autoScrollStep);
		}
		drag.x = event.clientX;
		drag.y = event.clientY;
		updateGap();
	}

	/** The gap under the pointer, and the line that shows it. */
	function updateGap() {
		if (!drag) return;
		const all = rows();
		const gap = rowGapAt(
			all.map((row) => row.getBoundingClientRect()),
			drag.y
		);
		const last = all[all.length - 1];
		const at = all[gap];
		drag.gap = gap;
		// (The gaps on either side of a file leave it where it is.)
		if (!last || !combine.orderWith(drag.ids, gap)) drag.line = null;
		else drag.line = at ? at.offsetTop : last.offsetTop + last.offsetHeight;
	}

	/** Scrolls the list while a file is dragged near its top or bottom edge. */
	function autoScrollStep() {
		if (!drag || !list) return;
		const rect = list.getBoundingClientRect();
		const edge = 24;
		let dy = 0;
		if (drag.y < rect.top + edge) dy = -Math.min(12, rect.top + edge - drag.y);
		else if (drag.y > rect.bottom - edge) dy = Math.min(12, drag.y - (rect.bottom - edge));
		if (dy !== 0) {
			list.scrollTop += dy;
			updateGap();
		}
		autoScroll = requestAnimationFrame(autoScrollStep);
	}

	function onPointerUp(event: PointerEvent) {
		if (list?.hasPointerCapture(event.pointerId)) list.releasePointerCapture(event.pointerId);
		const dropped = drag;
		const pressed = press;
		stopDrag();
		if (dropped) {
			if (dropped.line !== null) combine.moveFiles(dropped.ids, dropped.gap);
		} else if (pressed) {
			// Once the button is up: a press on one of several selected files may drag them all.
			select(pressed.id, event);
		}
	}

	/** Ends a press or a drag without moving anything. */
	function stopDrag() {
		cancelAnimationFrame(autoScroll);
		press = null;
		drag = null;
	}

	/** Esc drops the file where it was. */
	function onDragKey(event: KeyboardEvent) {
		if (event.key !== 'Escape' || !drag) return;
		event.preventDefault();
		event.stopPropagation();
		stopDrag();
	}

	// ----- keyboard -----

	function focusRow(id: number | undefined) {
		if (id !== undefined) list?.querySelector<HTMLElement>(`[data-file="${id}"]`)?.focus();
	}

	async function onKeyDown(event: KeyboardEvent, id: number) {
		// (Keys on a row's buttons are theirs.)
		if (event.target !== event.currentTarget) return;
		const ctrl = event.ctrlKey || event.metaKey;
		if (event.key !== 'ArrowUp' && event.key !== 'ArrowDown') {
			onSelectionKey(event, id, ctrl);
			return;
		}
		const direction = event.key === 'ArrowUp' ? -1 : 1;
		if (event.altKey && event.shiftKey && !ctrl) {
			event.preventDefault();
			if (!movable) return;
			combine.nudgeFiles(targets(id), direction);
			// The row's node moves with it: the keyboard focus stays on the file.
			await tick();
			focusRow(id);
		} else if (!event.altKey) {
			event.preventDefault();
			const next = combine.sources[combine.sources.findIndex((s) => s.id === id) + direction]?.id;
			if (next === undefined) return;
			// Ctrl moves the focus alone, for Space to add files here and there.
			if (!ctrl) combine.files.select(next, event.shiftKey ? 'range' : 'single');
			focusRow(next);
		}
	}

	/** Space selects (with Ctrl, adds or removes), Ctrl+A selects all, Delete leaves out, and
	 * Esc selects none. */
	function onSelectionKey(event: KeyboardEvent, id: number, ctrl: boolean) {
		if (event.altKey) return;
		if (event.key === ' ') select(id, event);
		else if (ctrl && !event.shiftKey && event.code === 'KeyA') combine.files.selectAll();
		else if (event.key === 'Delete' && !ctrl && !event.shiftKey) {
			if (!combine.running) combine.removeFiles(targets(id));
		} else if (event.key === 'Escape' && combine.files.selected.length) combine.files.setSelection([], null);
		else return;
		event.preventDefault();
		event.stopPropagation();
	}
</script>

<svelte:window onkeydowncapture={onDragKey} />

<ul
	bind:this={list}
	class="relative min-h-0 flex-1 overflow-y-auto overflow-x-hidden px-2"
	role="listbox"
	aria-multiselectable="true"
	aria-label="Files"
	onpointerdown={onPointerDown}
	onpointermove={onPointerMove}
	onpointerup={onPointerUp}
	onpointercancel={stopDrag}
	onlostpointercapture={stopDrag}
>
	{#each combine.sources as source (source.id)}
		{@const count = combine.pagesFrom(source.id)}
		{@const pages = pagesText(count, source.pages.length)}
		{@const selected = combine.files.selectedSet.has(source.id)}
		{@const several = targets(source.id).length > 1 ? `the ${targets(source.id).length.toLocaleString()} selected files` : null}
		<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
		<li
			class={[
				'combine-file group flex items-center gap-2 rounded-control py-1.5 pr-1 pl-2',
				!selected && 'hover:bg-hover',
				drag?.ids.includes(source.id) && 'opacity-40'
			]}
			role="option"
			aria-selected={selected}
			data-file={source.id}
			tabindex="0"
			aria-label="{source.name}, {pages}"
			aria-keyshortcuts={movable ? 'Alt+Shift+ArrowUp Alt+Shift+ArrowDown' : undefined}
			data-tip={movable ? 'Drag to reorder (Alt+Shift+Up or Down)' : undefined}
			onkeydown={(event) => void onKeyDown(event, source.id)}
		>
			{#if colors}
				<span
					class="size-2.5 shrink-0 rounded-full"
					style:background="var(--lectrix-source-{source.color})"
					aria-hidden="true"
				></span>
			{/if}
			<span class="min-w-0 flex-1">
				<span class="block truncate" data-tip={source.path}>{source.name}</span>
				<span class="block text-xs text-fg-muted">{pages}</span>
			</span>
			{#if count < source.pages.length}
				<button
					type="button"
					class="icon-button size-7 shrink-0"
					aria-label="Put back the pages of {several ?? source.name} that were removed"
					data-tip={several ? `Put back removed pages of ${several}` : 'Put back removed pages'}
					onclick={() => combine.restoreFiles(targets(source.id))}
				>
					<ArchiveRestore size={14} aria-hidden="true" />
				</button>
			{/if}
			{#if count > 0}
				<button
					type="button"
					class="icon-button size-7 shrink-0"
					aria-label="Leave out {several ?? source.name}"
					data-tip="Leave out {several ?? 'this file'}"
					onclick={() => combine.removeFiles(targets(source.id))}
				>
					<X size={14} aria-hidden="true" />
				</button>
			{/if}
		</li>
	{/each}
	{#if drag && drag.line !== null}
		<li class="combine-file-drop-line" style:top="{Math.max(0, drag.line - 1)}px" aria-hidden="true"></li>
	{/if}
</ul>

{#if drag}
	<div class="drag-ghost" style:left="{drag.x + 14}px" style:top="{drag.y + 14}px" aria-hidden="true">{drag.name}</div>
{/if}
