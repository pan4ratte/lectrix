<script lang="ts">
	// Shown when no document is open: the tools as cards (open a file, combine files...), or a
	// recent file to pick; in a wide window the tools are a column at the left, three cards
	// to a row, beside the recent files. A long list of recent files scrolls by itself, under
	// its heading. Recent files show as
	// a table of their names, when each was last opened and its size, or as a grid of their
	// first pages with the name, date and size under each (a switch beside the heading,
	// remembered in app data; switching brings the files in with a short animation). A click
	// on a row or card opens the file; the folder is in the name's tooltip. A star pins a file
	// to the top of the list, and a right-click offers opening it, pinning it, showing it in
	// its folder and removing it. Dragged onto a tool, a file is what the tool works on
	// (recentDrag.svelte.ts). After an update, a block beside the app's name says what it
	// brings and opens What's new. Also shown over open documents, from the title bar's icon and name.
	import { ArrowUpRight, BadgeCheck, FileImage, FolderOpen, GitCompareArrows, ImagePlus, LayoutGrid, Layers, List, Lock, LockOpen, Shrink, Signature, Sparkles, Star, TextCursorInput, X } from '@lucide/svelte';
	import { ContextMenu } from 'bits-ui';
	import type { Component } from 'svelte';
	import { cubicOut } from 'svelte/easing';

	import fileIconUrl from '#lib/assets/lectrix-file-icon-small.svg';
	import iconUrl from '#lib/assets/lectrix-icon.svg';
	import { APP_NAME } from '#lib/config.ts';
	import { openWhatsNew } from '#lib/features/changelog/announce.ts';
	import { toolMark } from '#lib/features/annotations/toolMark.ts';
	import { compressFile } from '#lib/features/compress/actions.ts';
	import { exportFile } from '#lib/features/export/actions.ts';
	import { fillSignFile } from '#lib/features/fillsign/actions.ts';
	import { signFile } from '#lib/features/signatures/sign.ts';
	import { prepareFile } from '#lib/features/forms/mode.ts';
	import { organizeFile } from '#lib/features/organize/actions.ts';
	import { protectFile } from '#lib/features/protect/actions.ts';
	import { unlockFile } from '#lib/features/unprotect/actions.ts';
	import { fileSize, fullDate, openedDate } from '#lib/format.ts';
	import {
		recentPreviewUrl,
		removeRecent,
		setRecentPinned,
		showRecentInFolder,
		toAppError,
		type RecentFile
	} from '#lib/ipc/index.ts';
	import type { CommandName } from '#lib/commands.ts';
	import { PLATFORM } from '#lib/platform.ts';
	import { scrollAxes } from '#lib/scrollAxes.ts';
	import { scrollFade } from '#lib/scrollFade.ts';
	import { app } from '#lib/stores/app.svelte.ts';

	import FileSymbol from './FileSymbol.svelte';
	import { NOTICE_MOTION_MS, NOTICE_SCALE } from './notices.ts';
	import { motionMs } from './panes.ts';
	import { endRecentDrag, recentDrag, startRecentDrag } from './recentDrag.svelte.ts';

	/** The update's note comes and goes as a notification does: it grows from a little
	 * smaller as it fades in, and shrinks as it fades out. Its row keeps its height, so
	 * nothing around it moves. At once with reduced motion. */
	function updateNoteMotion(_node: HTMLElement) {
		return {
			duration: motionMs(NOTICE_MOTION_MS),
			easing: cubicOut,
			css: (t: number) => `opacity: ${t}; scale: ${NOTICE_SCALE + (1 - NOTICE_SCALE) * t}`
		};
	}

	interface Tool {
		id: string;
		/** As a card names it: without the menus' "…". */
		label: string;
		/** One line on what it does, under the name. */
		description: string;
		icon: Component<{ size?: number; strokeWidth?: number; 'aria-hidden'?: boolean | 'true' }>;
		/** The command whose shortcut the card shows. */
		command?: CommandName;
		/** Starts it, asking for a file, or on the recent file at index `recent`. */
		run: (recent?: number) => void;
	}

	/** The tools, as cards in a grid of three columns; more will come. */
	const TOOLS: readonly Tool[] = [
		{ id: 'open', label: 'Open', description: 'Browse for a PDF', icon: FolderOpen, command: 'open', run: (recent) => recent === undefined ? void app.open() : void app.openRecent(recent) },
		{ id: 'create', label: 'Create PDF', description: 'Pictures and e-books to PDF', icon: ImagePlus, command: 'createPdf', run: (recent) => recent === undefined ? app.openCreate() : void app.createRecent(recent) },
		{ id: 'combine', label: 'Combine files', description: 'Merge files into one PDF', icon: Layers, run: (recent) => recent === undefined ? app.openCombine() : void app.combineRecent(recent) },
		{ id: 'organize', label: 'Organize pages', description: 'Reorder, split or replace', icon: LayoutGrid, run: (recent) => void organizeFile(recent) },
		{ id: 'unlock', label: 'Unlock', description: 'Remove a password', icon: LockOpen, command: 'unlockFile', run: (recent) => void unlockFile(recent) },
		{ id: 'protect', label: 'Protect', description: 'Add a password', icon: Lock, command: 'protectFile', run: (recent) => void protectFile(recent) },
		{ id: 'compress', label: 'Compress', description: 'Reduce file size', icon: Shrink, command: 'compressFile', run: (recent) => void compressFile(recent) },
		{ id: 'export', label: 'Export as images', description: 'Pages to PNG, JPEG or TIFF', icon: FileImage, run: (recent) => void exportFile(recent) },
		{ id: 'compare', label: 'Compare', description: 'Find what changed', icon: GitCompareArrows, command: 'compareFiles', run: (recent) => recent === undefined ? app.openCompare() : void app.compareRecent(recent) },
		{ id: 'fillSign', label: 'Fill & Sign', description: 'Type, tick and sign anywhere', icon: Signature, command: 'fillSign', run: (recent) => void fillSignFile(recent) },
		{ id: 'sign', label: 'Sign with certificate', description: 'Prove who signed it', icon: BadgeCheck, command: 'signWithCertificate', run: (recent) => void signFile(recent) },
		{ id: 'prepare', label: 'Prepare form', description: 'Add and edit form fields', icon: TextCursorInput, command: 'prepareForm', run: (recent) => void prepareFile(recent) }
	];

	/** A press's ripple, from where it was pressed in the card or row (CSS pixels of it, as
	 * any zoom of the page leaves them); none with reduced motion. */
	function ripple(card: HTMLElement, x: number, y: number) {
		if (matchMedia('(prefers-reduced-motion: reduce)').matches) return;
		const layer = card.querySelector('.start-ripples');
		if (!layer) return;
		const dot = document.createElement('span');
		dot.className = 'start-ripple';
		dot.style.left = `${x}px`;
		dot.style.top = `${y}px`;
		const done = () => dot.remove();
		dot.addEventListener('animationend', done, { once: true });
		dot.addEventListener('animationcancel', done, { once: true });
		// In case the animation never runs (the card hidden at once): gone after its time.
		setTimeout(done, 1000);
		layer.append(dot);
	}

	/** What a press ripples across: a tool's card, or the recent file's row the pressed
	 * button opens. */
	const rippleHost = (event: Event) => {
		const target = event.currentTarget as HTMLElement;
		return target.closest<HTMLElement>('.recent-row') ?? target;
	};

	function pressed(event: PointerEvent) {
		if (event.button !== 0) return;
		const card = rippleHost(event);
		const box = card.getBoundingClientRect();
		const scale = box.width ? card.offsetWidth / box.width : 1;
		ripple(card, (event.clientX - box.left) * scale, (event.clientY - box.top) * scale);
	}

	function keyed(event: KeyboardEvent) {
		if ((event.key !== 'Enter' && event.key !== ' ') || event.repeat) return;
		const card = rippleHost(event);
		ripple(card, card.offsetWidth / 2, card.offsetHeight / 2);
	}

	/** The recent file being dragged, once it is a drag and not a click. */
	const dragged = $derived(recentDrag.current?.moving ? recentDrag.current : null);
	$effect(() => {
		document.documentElement.classList.toggle('recent-dragging', dragged !== null);
	});
	// The start screen goes away under a drag (a file opened from File Explorer).
	$effect(() => () => {
		endRecentDrag();
		document.documentElement.classList.remove('recent-dragging');
	});

	const isDragged = (file: RecentFile) => dragged?.file.index === file.index;

	/** A file dropped on a tool: the tool works on it. The list may have changed under the
	 * drag (a file opened in another window), so the file is looked up in it again. */
	async function dropOn(file: RecentFile, id: string, x: number, y: number) {
		const now = app.recent.find((r) => r.name === file.name && r.folder === file.folder);
		const tool = TOOLS.find((t) => t.id === id);
		if (!now || !tool) return;
		const card = document.querySelector<HTMLElement>(`[data-tool="${id}"]`);
		if (card) {
			const box = card.getBoundingClientRect();
			ripple(card, x - box.left, y - box.top);
		}
		try {
			if (!(await app.recentGone(now.index))) tool.run(now.index);
		} catch (e) {
			app.showError(toAppError(e));
		}
	}

	/** The table or the grid was picked since the start screen showed: the files come in
	 * animated (not the first time they show). */
	let switched = $state(false);
	/** How many files come in one after another; the rest come with the last of them. */
	const STAGGERED = 8;

	function showAs(grid: boolean) {
		if (app.recentFilesGrid === grid) return;
		switched = true;
		app.recentFilesGrid = grid;
	}

	/** The widest a preview shows, CSS pixels; rendered for the screen's pixel ratio. */
	const PREVIEW_WIDTH = 200;

	/** Previews that loaded, and ones that could not be made (shown as the file icon). */
	let loaded = $state<Record<string, true>>({});
	let failed = $state<Record<string, true>>({});

	async function remove(index: number) {
		await removeRecent(index).catch(() => {});
		await app.refreshRecent();
	}

	/** Pinned files stay at the top of the list, in the order they were pinned. */
	async function pin(file: RecentFile, pinned: boolean) {
		await setRecentPinned(file.index, pinned).catch(() => {});
		await app.refreshRecent();
	}

	async function showInFolder(file: RecentFile) {
		try {
			await showRecentInFolder(file.index);
		} catch (e) {
			app.showError(toAppError(e));
		}
	}

	/** As each system's own file manager words it. */
	const SHOW_IN_FOLDER = PLATFORM === 'macos' ? 'Show in Finder' : PLATFORM === 'linux' ? 'Show in folder' : 'Open file location';

	function previewUrl(file: RecentFile): string {
		const ratio = typeof devicePixelRatio === 'number' ? devicePixelRatio : 1;
		return recentPreviewUrl(file.index, file.openedAt, Math.min(1024, PREVIEW_WIDTH * ratio));
	}

	const folderTip = (file: RecentFile) => (file.exists ? file.folder : `Not found: ${file.folder}`);
	const sizeText = (file: RecentFile) => (file.size === null ? 'Not found' : fileSize(file.size));
</script>

{#snippet pinButton(file: RecentFile, className: string, size: number)}
	<button
		type="button"
		class="icon-button recent-pin {className}"
		class:recent-pinned={file.pinned}
		aria-label="Pin {file.name}"
		aria-pressed={file.pinned}
		data-tip={file.pinned ? 'Unpin' : 'Pin'}
		onclick={() => void pin(file, !file.pinned)}
	>
		<Star {size} fill={file.pinned ? 'currentColor' : 'none'} aria-hidden="true" />
	</button>
{/snippet}

{#snippet folderButton(file: RecentFile, className: string, size: number)}
	<button
		type="button"
		class="icon-button recent-folder {className}"
		aria-label="{SHOW_IN_FOLDER}: {file.name}"
		data-tip={SHOW_IN_FOLDER}
		onclick={() => void showInFolder(file)}
	>
		<FolderOpen {size} aria-hidden="true" />
	</button>
{/snippet}

{#snippet fileMenu(file: RecentFile)}
	<ContextMenu.Portal>
		<ContextMenu.Content class="menu-content">
			<ContextMenu.Item class="menu-item" onSelect={() => void app.openRecent(file.index)}>Open</ContextMenu.Item>
			<ContextMenu.Item class="menu-item" onSelect={() => void pin(file, !file.pinned)}>
				{file.pinned ? 'Unpin' : 'Pin to the top of the list'}
			</ContextMenu.Item>
			<ContextMenu.Item class="menu-item" onSelect={() => void showInFolder(file)}>{SHOW_IN_FOLDER}</ContextMenu.Item>
			<ContextMenu.Separator class="menu-separator" />
			<ContextMenu.Item class="menu-item" onSelect={() => void remove(file.index)}>Remove from the list</ContextMenu.Item>
		</ContextMenu.Content>
	</ContextMenu.Portal>
{/snippet}

{#snippet removeButton(file: RecentFile, className: string, size: number)}
	<button
		type="button"
		class="icon-button recent-remove {className}"
		aria-label="Remove {file.name} from the list"
		data-tip="Remove from list"
		onclick={() => void remove(file.index)}
	>
		<X {size} aria-hidden="true" />
	</button>
{/snippet}

<div class="start-screen flex h-full flex-col items-center overflow-auto" {@attach scrollAxes}>
	<div class="start-content" class:start-split={app.recent.length > 0 && app.settings?.startLayout !== 'oneColumn'}>
		<!-- The heading over the tools' first column, and an update's note over the other two. -->
		<div class="start-header">
			<div class="flex min-w-0 items-center gap-[16px]">
				<!-- Decorative: the heading names the app. The icon's rounded square is 46 px; the
				     image has a margin round it. -->
				<img src={iconUrl} alt="" width="57" height="57" class="start-icon" draggable="false" />
				<h1 class="start-title min-w-0">{APP_NAME}</h1>
			</div>
			{#if app.updatedTo !== null}
				<div class="start-update" role="status" transition:updateNoteMotion>
					<!-- The whole block, but the close button over its end. -->
					<button
						type="button"
						class="start-update-open"
						onclick={() => {
							app.updatedTo = null;
							openWhatsNew();
						}}
					>
						<span class="shrink-0 text-accent"><Sparkles size={18} aria-hidden="true" /></span>
						<span class="start-update-text">
							<span class="start-update-title truncate">{app.updatedTo.version ? `What’s new in ${app.updatedTo.version}` : 'What’s new'}</span>
							{#if app.updatedTo.headline}
								<span class="start-update-headline truncate">{app.updatedTo.headline}</span>
							{/if}
						</span>
					</button>
					<button type="button" class="icon-button start-update-dismiss" aria-label="Dismiss" onclick={() => (app.updatedTo = null)}>
						<X size={14} aria-hidden="true" />
					</button>
				</div>
			{/if}
		</div>
		<div class="start-body">
			<div class="start-tools">
				{#each TOOLS as tool (tool.id)}
					{@const shortcut = tool.command ? app.shortcut(tool.command) : ''}
					<button
						type="button"
						class="start-tool"
						class:start-tool-drop={dragged?.tool === tool.id}
						data-tool={tool.id}
						aria-labelledby="start-tool-{tool.id}"
						aria-describedby={shortcut ? `start-tool-${tool.id}-about start-tool-${tool.id}-keys` : `start-tool-${tool.id}-about`}
						onpointerdown={pressed}
						onkeydown={keyed}
						onclick={() => tool.run()}
					>
						<span class="start-ripples" aria-hidden="true"></span>
						<span class="start-tool-top">
							<span class="start-tool-icon"><tool.icon size={22} aria-hidden="true" /></span>
							{#if shortcut}
								<span id="start-tool-{tool.id}-keys" class="start-tool-shortcut">{shortcut}</span>
							{:else}
								<span class="start-tool-arrow" aria-hidden="true"><ArrowUpRight size={18} /></span>
							{/if}
						</span>
						<span class="start-tool-text">
							<span id="start-tool-{tool.id}" class="start-tool-label truncate">{tool.label}</span>
							<span id="start-tool-{tool.id}-about" class="start-tool-description">{tool.description}</span>
						</span>
					</button>
				{/each}
			</div>

			{#if app.recent.length}
				<div class="start-recent">
					<div class="recent-head flex items-center justify-between gap-4">
						<h2 id="recent-heading" class="recent-heading">Recent files</h2>
						<!-- The mark of the view shown glides to the one picked, as the active tool's does. -->
						<div class="tool-group flex gap-[4px]" role="group" aria-label="Show recent files as" {@attach toolMark}>
							<span class="tool-mark" aria-hidden="true" hidden></span>
							<button
								type="button"
								class="icon-button tool-button"
								aria-label="List"
								data-tip="List"
								aria-pressed={!app.recentFilesGrid}
								onclick={() => showAs(false)}
							>
								<List size={18} aria-hidden="true" />
							</button>
							<button
								type="button"
								class="icon-button tool-button"
								aria-label="Grid"
								data-tip="Grid"
								aria-pressed={app.recentFilesGrid}
								onclick={() => showAs(true)}
							>
								<LayoutGrid size={18} aria-hidden="true" />
							</button>
						</div>
					</div>

					<div class="recent-area">
						<div class="recent-scroll" class:recent-scroll-grid={app.recentFilesGrid} {@attach scrollFade}>
							{#if app.recentFilesGrid}
								<ul class="recent-grid" class:recent-enter={switched} aria-labelledby="recent-heading">
									{#each app.recent as file, i (file.index)}
										{@const url = previewUrl(file)}
										<ContextMenu.Root>
											<ContextMenu.Trigger>
												{#snippet child({ props })}
													<li {...props} class="recent-card" class:recent-missing={!file.exists} class:recent-dragged={isDragged(file)} style:--recent-i={Math.min(i, STAGGERED)}>
														<button
															type="button"
															class="recent-open"
															data-tip={folderTip(file)}
															onpointerdown={(e) => startRecentDrag(file, e, dropOn)}
															onclick={() => void app.openRecent(file.index)}
														>
															<span class="recent-preview">
																{#if file.exists && !failed[url]}
																	<img
																		src={url}
																		alt=""
																		class="recent-page"
																		class:recent-page-loaded={loaded[url]}
																		draggable="false"
																		decoding="async"
																		onload={() => (loaded[url] = true)}
																		onerror={() => (failed[url] = true)}
																	/>
																{/if}
																{#if !file.exists || failed[url]}
																	<!-- Decorative: the name says what it is. -->
																	<img src={fileIconUrl} alt="" class="h-12 w-auto" draggable="false" />
																{/if}
															</span>
															<span class="recent-name">{file.name}</span>
															<span class="recent-details">
																<span data-tip={fullDate(file.openedAt)}>{openedDate(file.openedAt)}</span>
																<span aria-hidden="true">·</span>
																<span class="tabular-nums">{sizeText(file)}</span>
															</span>
														</button>
														{@render pinButton(file, 'recent-card-button recent-card-pin size-7', 14)}
														{@render removeButton(file, 'recent-card-button recent-card-remove size-7', 14)}
													</li>
												{/snippet}
											</ContextMenu.Trigger>
											{@render fileMenu(file)}
										</ContextMenu.Root>
									{/each}
								</ul>
							{:else}
								<ul class="recent-list" class:recent-enter={switched} aria-labelledby="recent-heading">
									{#each app.recent as file, i (file.index)}
										<ContextMenu.Root>
											<ContextMenu.Trigger>
												{#snippet child({ props })}
													<li
														{...props}
														class="recent-row"
														class:recent-missing={!file.exists}
														class:recent-row-pinned={file.pinned}
														class:recent-dragged={isDragged(file)}
														style:--recent-i={Math.min(i, STAGGERED)}
													>
														<span class="start-ripples" aria-hidden="true"></span>
														<button
															type="button"
															class="recent-open recent-open-row"
															onpointerdown={(e) => {
																pressed(e);
																startRecentDrag(file, e, dropOn);
															}}
															onkeydown={keyed}
															onclick={() => void app.openRecent(file.index)}
														>
															<span class="recent-file-tile">
																<!-- Decorative: the name says what it is. -->
																<FileSymbol />
																{#if file.pinned}
																	<!-- Decorative: the row's Pin button says it is pinned. -->
																	<span class="recent-pin-mark"><Star size={14} aria-hidden="true" /></span>
																{/if}
															</span>
															<span class="recent-file-text">
																<span class="recent-file-name">{file.name}</span>
																<span class="recent-file-details">
																	<span>{openedDate(file.openedAt)}</span>
																	<span aria-hidden="true">·</span>
																	<span class="recent-file-size tabular-nums">{sizeText(file)}</span>
																	<span aria-hidden="true">·</span>
																	<span class="recent-file-folder">{file.exists ? file.folder : `Not found: ${file.folder}`}</span>
																</span>
															</span>
														</button>
														<span class="recent-actions">
															{@render folderButton(file, '', 16)}
															{@render pinButton(file, '', 16)}
															{@render removeButton(file, '', 16)}
														</span>
													</li>
												{/snippet}
											</ContextMenu.Trigger>
											{@render fileMenu(file)}
										</ContextMenu.Root>
									{/each}
								</ul>
							{/if}
						</div>
					</div>
				</div>
			{/if}
		</div>
	</div>
</div>

<!-- The file being dragged, following the pointer. -->
{#if dragged}
	<div class="panel-drag-ghost recent-drag-ghost" style:left="{dragged.x + 12}px" style:top="{dragged.y + 12}px" aria-hidden="true">
		<span class="recent-drag-icon"><FileSymbol /></span>
		<span class="truncate">{dragged.file.name}</span>
	</div>
{/if}
