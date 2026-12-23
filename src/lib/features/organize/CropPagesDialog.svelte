<script lang="ts">
	// Crop pages (section 6.7): the margins of the crop, typed or dragged as a frame over
	// the page, which shows its whole MediaBox; Remove white margins finds them from what
	// the page shows, No crop takes the crop away. They go on the pages it was opened for,
	// on all, or on the odd or even ones, each page cropped inside its own MediaBox as it
	// shows. Nothing outside the frame is deleted. One step to undo.
	import { ChevronLeft, ChevronRight } from '@lucide/svelte';
	import { Dialog } from 'bits-ui';
	import { untrack } from 'svelte';

	import Dropdown from '#lib/components/Dropdown.svelte';
	import { held } from '#lib/components/held.svelte.ts';
	import { sizeUnit } from '#lib/features/create/options.ts';
	import { pageName } from '#lib/features/viewer/pagebox.ts';
	import { cropView, type CropMargins, type CropPreview, whiteMargins } from '#lib/ipc/index.ts';
	import { app } from '#lib/stores/app.svelte.ts';

	import { type CropScope, dragged, fits, type Grip, marginText, NO_MARGINS, parseMargin, scopePages, type Side } from './crop.ts';

	/** The room the page has in the dialog, in CSS pixels. */
	const BOX = { width: 280, height: 340 };

	const last = held(() => app.cropRequest);
	const request = $derived(last.current);
	const tab = $derived(request ? (app.tabs.find((t) => t.id === request.tabId) ?? null) : null);
	const locale = typeof navigator === 'undefined' ? 'en-US' : navigator.language;
	const unit = sizeUnit(locale);

	let scope = $state<CropScope>('picked');
	let margins = $state<CropMargins>({ ...NO_MARGINS });
	/** The margins as typed: what is shown in the fields. */
	let texts = $state<Record<Side, string>>({ top: '0', right: '0', bottom: '0', left: '0' });
	let wrong = $state<Side | null>(null);
	/** The page shown, of those cropped. */
	let shown = $state(0);
	let preview = $state<{ page: number; view: CropPreview } | null>(null);
	let error = $state('');
	let busy = $state(false);
	let finding = $state(false);

	const targets = $derived(tab && request ? scopePages(scope, request.pages, tab.pageCount) : []);
	const name = (page: number) => pageName(page, tab?.displayLabels ?? null);
	const scopes = $derived.by(() => {
		if (!tab || !request) return [];
		const picked = request.pages.length;
		const options: { value: CropScope; label: string }[] = [
			{ value: 'picked', label: picked === 1 ? `Page ${name(request.pages[0]!)}` : `The ${picked.toLocaleString()} selected pages` }
		];
		if (tab.pageCount > 1) {
			options.push(
				{ value: 'all', label: `All ${tab.pageCount.toLocaleString()} pages` },
				{ value: 'odd', label: 'Pages 1, 3, 5…' },
				{ value: 'even', label: 'Pages 2, 4, 6…' }
			);
		}
		return options;
	});

	function show(next: CropMargins) {
		margins = next;
		texts = {
			top: marginText(next.top, locale),
			right: marginText(next.right, locale),
			bottom: marginText(next.bottom, locale),
			left: marginText(next.left, locale)
		};
		wrong = null;
	}

	// Each time it opens: the pages it was opened for, the first of them shown, and its
	// margins now once it is drawn.
	let seeded = false;
	$effect(() => {
		if (!request) return;
		untrack(() => {
			scope = 'picked';
			shown = [...request.pages].sort((a, b) => a - b)[0] ?? 0;
			preview = null;
			error = '';
			busy = false;
			finding = false;
			seeded = false;
			show({ ...NO_MARGINS });
		});
	});

	// The page shown stays one of those cropped.
	$effect(() => {
		const list = targets;
		untrack(() => {
			if (list.length && !list.includes(shown)) shown = list[0]!;
		});
	});

	// The page shown, drawn whole.
	$effect(() => {
		if (!tab || !request) return;
		const page = shown;
		const id = tab.id;
		// (Drawn again once the document changes: after an undo, say.)
		void tab.state.revision;
		const width = Math.round(BOX.width * Math.min(window.devicePixelRatio || 1, 3));
		cropView(id, page, width).then(
			(view) => {
				if (app.cropRequest?.tabId !== id || shown !== page) return;
				preview = { page, view };
				if (!seeded) {
					seeded = true;
					show(view.margins);
				}
			},
			(e) => {
				error = 'Lectrix couldn’t draw this page.';
				console.error(e);
			}
		);
	});

	const view = $derived(preview?.view ?? null);
	const scale = $derived(view ? Math.min(BOX.width / view.width, BOX.height / view.height) : 1);
	const frame = $derived(
		view
			? {
					x: margins.left * scale,
					y: margins.top * scale,
					width: Math.max(0, (view.width - margins.left - margins.right) * scale),
					height: Math.max(0, (view.height - margins.top - margins.bottom) * scale)
				}
			: null
	);

	function typed(side: Side, text: string) {
		texts[side] = text;
		const points = parseMargin(text, locale);
		if (points === null) {
			wrong = side;
			return;
		}
		wrong = null;
		margins = { ...margins, [side]: points };
	}

	function settle(side: Side) {
		if (wrong !== side) texts[side] = marginText(margins[side], locale);
	}

	// ----- the frame dragged -----
	let drag: { grip: Grip; x: number; y: number; from: CropMargins; pointer: number } | null = null;

	function grab(event: PointerEvent, grip: Grip) {
		if (!view || event.button !== 0) return;
		event.preventDefault();
		event.stopPropagation();
		(event.currentTarget as Element).setPointerCapture(event.pointerId);
		drag = { grip, x: event.clientX, y: event.clientY, from: { ...margins }, pointer: event.pointerId };
	}

	function move(event: PointerEvent) {
		if (!drag || !view || event.pointerId !== drag.pointer) return;
		const dx = (event.clientX - drag.x) / scale;
		const dy = (event.clientY - drag.y) / scale;
		show(dragged(drag.from, drag.grip, dx, dy, view.width, view.height));
	}

	function release(event: PointerEvent) {
		if (drag?.pointer === event.pointerId) drag = null;
	}

	const GRIPS: { grip: Grip; x: 0 | 0.5 | 1; y: 0 | 0.5 | 1; cursor: string }[] = [
		{ grip: 'nw', x: 0, y: 0, cursor: 'nwse-resize' },
		{ grip: 'n', x: 0.5, y: 0, cursor: 'ns-resize' },
		{ grip: 'ne', x: 1, y: 0, cursor: 'nesw-resize' },
		{ grip: 'e', x: 1, y: 0.5, cursor: 'ew-resize' },
		{ grip: 'se', x: 1, y: 1, cursor: 'nwse-resize' },
		{ grip: 's', x: 0.5, y: 1, cursor: 'ns-resize' },
		{ grip: 'sw', x: 0, y: 1, cursor: 'nesw-resize' },
		{ grip: 'w', x: 0, y: 0.5, cursor: 'ew-resize' }
	];

	async function removeWhite() {
		if (!tab || finding) return;
		finding = true;
		error = '';
		try {
			const found = await whiteMargins(tab.id, shown);
			if (found) show(found);
			else error = `Page ${name(shown)} shows nothing to crop to.`;
		} catch (e) {
			error = 'Lectrix couldn’t look at this page.';
			console.error(e);
		} finally {
			finding = false;
		}
	}

	function step(by: -1 | 1) {
		const at = targets.indexOf(shown);
		const next = targets[at + by];
		if (next !== undefined) shown = next;
	}

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		if (!app.cropRequest || !tab || !view || busy) return;
		if (wrong) {
			error = `Enter each margin as a number from 0, in ${unit === 'in' ? 'inches' : 'millimetres'}.`;
			return;
		}
		if (!fits(margins, view.width, view.height)) {
			error = `Those margins leave too little of page ${name(shown)}.`;
			return;
		}
		error = '';
		busy = true;
		const change = await app.apply(tab, { kind: 'cropPages', pages: targets, margins: $state.snapshot(margins) });
		busy = false;
		if (change) app.cropRequest = null;
	}
</script>

<Dialog.Root
	open={app.cropRequest !== null}
	onOpenChange={(open) => {
		if (!open && !busy) app.cropRequest = null;
	}}
>
	<Dialog.Portal>
		<Dialog.Overlay class="dialog-overlay" />
		<Dialog.Content class="dialog-content max-h-[calc(100vh-32px)] w-[640px] overflow-x-hidden overflow-y-auto" data-crop-dialog>
			{#if request && tab}
				<Dialog.Title class="text-base font-semibold">Crop pages</Dialog.Title>
				<Dialog.Description class="mt-1 text-sm text-fg-muted">
					What lies outside the frame is hidden, not deleted: margins of 0 show it again.
				</Dialog.Description>
				<form class="mt-4 flex flex-col gap-4" onsubmit={submit}>
					<div class="flex gap-5">
						<div class="flex shrink-0 flex-col items-center gap-2" style:width="{BOX.width}px">
							<div class="relative flex items-center justify-center bg-canvas" style:width="{BOX.width}px" style:height="{BOX.height}px">
								{#if view && frame}
									<div
										class="relative touch-none select-none"
										style:width="{view.width * scale}px"
										style:height="{view.height * scale}px"
										aria-hidden="true"
										data-crop-preview
									>
										<img src={view.image} alt="" class="block h-full w-full shadow-[0_0_0_1px_var(--color-line)]" draggable="false" />
										<svg class="absolute inset-0 h-full w-full" aria-hidden="true">
											<path
												style:fill="var(--lectrix-overlay)"
												fill-rule="evenodd"
												d="M0 0H{view.width * scale}V{view.height * scale}H0Z M{frame.x} {frame.y}h{frame.width}v{frame.height}h{-frame.width}Z"
											/>
										</svg>
										<!-- The fields beside it do what the frame does, by keyboard; the page is hidden from
										     assistive technology. -->
										<!-- svelte-ignore a11y_no_static_element_interactions -->
										<div
											class="absolute cursor-move border-2 border-accent"
											style:left="{frame.x}px"
											style:top="{frame.y}px"
											style:width="{frame.width}px"
											style:height="{frame.height}px"
											onpointerdown={(e) => grab(e, 'move')}
											onpointermove={move}
											onpointerup={release}
											onpointercancel={release}
											data-crop-frame
										></div>
										{#each GRIPS as g (g.grip)}
											<!-- svelte-ignore a11y_no_static_element_interactions -->
											<div
												class="absolute size-[10px] -translate-1/2 rounded-[2px] border border-accent bg-surface"
												style:left="{frame.x + frame.width * g.x}px"
												style:top="{frame.y + frame.height * g.y}px"
												style:cursor={g.cursor}
												onpointerdown={(e) => grab(e, g.grip)}
												onpointermove={move}
												onpointerup={release}
												onpointercancel={release}
												data-crop-grip={g.grip}
											></div>
										{/each}
									</div>
								{:else}
									<span class="text-sm text-fg-muted">Drawing the page…</span>
								{/if}
							</div>
							<div class="flex items-center gap-1 text-sm">
								<button
									type="button"
									class="icon-button"
									aria-label="Previous page"
									disabled={targets.indexOf(shown) <= 0}
									onclick={() => step(-1)}
								>
									<ChevronLeft size={16} aria-hidden="true" />
								</button>
								<span class="tabular-nums" aria-live="polite" data-crop-shown>
									Page {name(shown)}{targets.length > 1 ? `, ${(targets.indexOf(shown) + 1).toLocaleString()} of ${targets.length.toLocaleString()}` : ''}
								</span>
								<button
									type="button"
									class="icon-button"
									aria-label="Next page"
									disabled={targets.indexOf(shown) >= targets.length - 1}
									onclick={() => step(1)}
								>
									<ChevronRight size={16} aria-hidden="true" />
								</button>
							</div>
						</div>
						<div class="flex min-w-0 flex-1 flex-col gap-4 text-sm">
							<fieldset class="flex flex-col gap-1.5">
								<legend class="mb-1.5 font-medium">Margins, in {unit === 'in' ? 'inches' : 'millimetres'}</legend>
								<div class="grid grid-cols-[auto_1fr_auto_1fr] items-center gap-x-2 gap-y-1.5">
									{#each [['top', 'Top'], ['bottom', 'Bottom'], ['left', 'Left'], ['right', 'Right']] as const as [side, label] (side)}
										<label for="crop-{side}">{label}</label>
										<input
											id="crop-{side}"
											class="field h-7 w-16 min-w-0 tabular-nums"
											inputmode="decimal"
											value={texts[side]}
											aria-invalid={wrong === side}
											oninput={(e) => typed(side, e.currentTarget.value)}
											onchange={() => settle(side)}
											data-crop-margin={side}
										/>
									{/each}
								</div>
							</fieldset>
							<div class="flex flex-wrap gap-2">
								<button type="button" class="button" disabled={finding || !view} onclick={() => void removeWhite()} data-crop-white>
									Remove white margins
								</button>
								<button type="button" class="button" onclick={() => show({ ...NO_MARGINS })} data-crop-none>No crop</button>
							</div>
							<div class="flex flex-col gap-1.5">
								<span class="font-medium" aria-hidden="true">Crop</span>
								<Dropdown class="h-7 min-w-0" bind:value={scope} label="Pages to crop" options={scopes} />
								<p class="text-xs text-fg-muted">Each page is cropped inside its own page box, by these margins.</p>
							</div>
							{#if error}
								<p class="text-danger" role="alert">{error}</p>
							{/if}
						</div>
					</div>
					<div class="flex justify-end gap-2">
						<button type="button" class="button" disabled={busy} onclick={() => (app.cropRequest = null)}>Cancel</button>
						<button type="submit" class="button button-primary" disabled={busy || !view} data-crop-submit>Crop</button>
					</div>
				</form>
			{/if}
		</Dialog.Content>
	</Dialog.Portal>
</Dialog.Root>
