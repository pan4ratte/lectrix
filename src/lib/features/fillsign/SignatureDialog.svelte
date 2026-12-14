<script lang="ts">
	// Fill & Sign's signature and initials (section 6.15): typed in an installed handwriting
	// font, drawn with the pointer or a pen, or taken from a picture (its paper made
	// transparent by Rust). Kept for next time in Lectrix's data folder unless that box is
	// cleared; either way it is placed at once.
	import { Image as ImageIcon, Keyboard, PenLine } from '@lucide/svelte';
	import { Dialog } from 'bits-ui';
	import { untrack } from 'svelte';

	import Segmented from '#lib/components/Segmented.svelte';
	import { pickSignatureImage, signatureFonts, toAppError, type SignatureInkInput } from '#lib/ipc/index.ts';
	import { app } from '#lib/stores/app.svelte.ts';

	import { initialsOf, padStrokes } from './fillsign.ts';
	import InkPreview from './InkPreview.svelte';
	import { signatures } from './signatures.svelte.ts';

	type Way = 'type' | 'draw' | 'image';
	const WAYS = [
		{ value: 'type', label: 'Type', icon: Keyboard },
		{ value: 'draw', label: 'Draw', icon: PenLine },
		{ value: 'image', label: 'Image', icon: ImageIcon }
	] as const;

	/** The drawing pad, in its own units (CSS pixels), and the pen's width. */
	const PAD_W = 440;
	const PAD_H = 150;
	const PEN = 2.5;

	const open = $derived(signatures.dialog !== null);
	const slot = $derived(signatures.dialog?.slot ?? 'signature');
	const name = $derived(slot === 'signature' ? 'signature' : 'initials');

	let way = $state<Way>('type');
	let typed = $state('');
	let fonts = $state<string[] | null>(null);
	let font = $state('');
	let lines = $state.raw<[number, number][][]>([]);
	let drawing = false;
	let picture = $state<string | null>(null);
	let keep = $state(true);
	let error = $state('');
	let busy = $state(false);

	// Each time it opens: what the one in use is, or an empty start.
	$effect(() => {
		if (!open) return;
		untrack(() => {
			const now = signatures.of(slot);
			error = '';
			busy = false;
			keep = now ? signatures.kept(slot) : true;
			lines = now?.kind === 'strokes' ? now.lines : [];
			picture = now?.kind === 'image' ? now.png : null;
			typed = now?.kind === 'typed' ? now.text : '';
			if (now?.kind === 'typed') font = now.font;
			way = now?.kind === 'strokes' ? 'draw' : now?.kind === 'image' ? 'image' : 'type';
			// Initials typed from the signature typed, as a start.
			const signature = signatures.of('signature');
			if (!now && slot === 'initials' && signature?.kind === 'typed') {
				typed = initialsOf(signature.text);
				font = signature.font;
			}
			if (fonts === null) void loadFonts();
		});
	});

	async function loadFonts() {
		try {
			fonts = await signatureFonts();
		} catch (e) {
			fonts = [];
			app.showError(toAppError(e));
		}
		if (fonts && !fonts.includes(font)) font = fonts[0] ?? '';
	}

	/** What the dialog makes now, or null while it is empty. */
	const ink = $derived.by((): SignatureInkInput | null => {
		if (way === 'type') return typed.trim() ? { kind: 'typed', text: typed.trim(), font } : null;
		if (way === 'draw') return padStrokes(lines, PEN);
		return picture ? { kind: 'image', png: picture } : null;
	});

	// ----- the pad -----

	let pad: SVGSVGElement | undefined = $state();

	function padPoint(event: PointerEvent): [number, number] {
		const r = pad!.getBoundingClientRect();
		return [((event.clientX - r.left) / r.width) * PAD_W, ((event.clientY - r.top) / r.height) * PAD_H];
	}

	function onPadDown(event: PointerEvent) {
		if (event.button !== 0 || !pad) return;
		event.preventDefault();
		pad.setPointerCapture(event.pointerId);
		drawing = true;
		lines = [...lines, [padPoint(event)]];
	}

	function onPadMove(event: PointerEvent) {
		if (!drawing || !pad) return;
		const last = lines[lines.length - 1];
		if (!last) return;
		// Every point the pen gave, coalesced ones too, for a smooth line.
		const events = event.getCoalescedEvents?.() ?? [event];
		const points = events.map(padPoint);
		lines = [...lines.slice(0, -1), [...last, ...points]];
	}

	function onPadUp() {
		drawing = false;
	}

	async function choosePicture() {
		error = '';
		try {
			const got = await pickSignatureImage();
			if (got) picture = got.png;
		} catch (e) {
			const err = toAppError(e);
			error = err.suggestion ? `${err.message} ${err.suggestion}` : err.message;
		}
	}

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		const made = ink;
		const then = signatures.dialog?.then ?? null;
		if (!made || busy) return;
		busy = true;
		const ok = await signatures.set(slot, made, keep);
		busy = false;
		if (!ok) return;
		signatures.dialog = null;
		then?.(made);
	}

	function close() {
		signatures.dialog = null;
	}
</script>

<Dialog.Root
	{open}
	onOpenChange={(next) => {
		if (!next) close();
	}}
>
	<Dialog.Portal>
		<Dialog.Overlay class="dialog-overlay" />
		<Dialog.Content class="dialog-content w-[500px]" onCloseAutoFocus={() => app.active?.viewer?.focus()} data-signature-dialog>
			<Dialog.Title class="text-base font-semibold">{signatures.of(slot) ? 'Change' : 'Add'} {name}</Dialog.Title>
			<Dialog.Description class="mt-1 text-sm text-fg-muted">
				Type it, draw it, or take it from a picture. It is drawn into the page, not signed digitally.
			</Dialog.Description>
			<form class="mt-4 flex flex-col gap-4" onsubmit={submit}>
				<Segmented value={way} options={WAYS} onchange={(v) => (way = v as Way)} labelledby="signature-way" />
				<span id="signature-way" class="sr-only">How to make the {name}</span>

				{#if way === 'type'}
					<label class="flex flex-col gap-1 text-sm">
						{slot === 'signature' ? 'Your name' : 'Your initials'}
						<!-- svelte-ignore a11y_autofocus -->
						<input class="field h-[30px]" bind:value={typed} maxlength="100" spellcheck="false" autofocus data-signature-text />
					</label>
					<div class="flex flex-col gap-1 text-sm">
						<span id="signature-font">Style</span>
						{#if fonts === null}
							<p class="text-fg-muted">Looking for handwriting fonts…</p>
						{:else}
							<div class="signature-fonts" role="radiogroup" aria-labelledby="signature-font">
								{#each fonts.length ? fonts : [''] as f (f)}
									<label class="signature-font" data-signature-font={f}>
										<input type="radio" bind:group={font} value={f} class="sr-only" />
										<span class="sr-only">{f || 'Standard'}</span>
										<span class="signature-sample" aria-hidden="true">
											{#if typed.trim()}
												<InkPreview ink={{ kind: 'typed', text: typed.trim(), font: f }} height={34} />
											{:else}
												<span class="text-fg-muted" style:font-family={f ? `"${f}", cursive` : 'serif'}>{f || 'Standard'}</span>
											{/if}
										</span>
									</label>
								{/each}
							</div>
							{#if !fonts.length}
								<p class="text-fg-muted">No handwriting fonts are installed, so your name is written in a standard font.</p>
							{/if}
						{/if}
					</div>
				{:else if way === 'draw'}
					<div class="flex flex-col gap-1 text-sm">
						<div class="flex items-center">
							<span class="flex-1">Draw it with the mouse, a pen or a finger</span>
							<button type="button" class="button h-[26px]" disabled={!lines.length} onclick={() => (lines = [])} data-signature-clear>Clear</button>
						</div>
						<svg
							bind:this={pad}
							class="signature-pad"
							viewBox="0 0 {PAD_W} {PAD_H}"
							role="img"
							aria-label="Drawing pad for the {name}"
							onpointerdown={onPadDown}
							onpointermove={onPadMove}
							onpointerup={onPadUp}
							onpointercancel={onPadUp}
							data-signature-pad
						>
							<line x1="20" y1={PAD_H - 36} x2={PAD_W - 20} y2={PAD_H - 36} class="signature-pad-line" />
							{#each lines as line, i (i)}
								<polyline
									points={line.map(([x, y]) => `${x},${y}`).join(' ')}
									fill="none"
									stroke="currentColor"
									stroke-width={PEN}
									stroke-linecap="round"
									stroke-linejoin="round"
								/>
							{/each}
						</svg>
					</div>
				{:else}
					<div class="flex flex-col gap-2 text-sm">
						<p class="text-fg-muted">A photo or a scan of your {name} on white paper: the paper is made transparent.</p>
						<div class="signature-picture">
							{#if picture}
								<InkPreview ink={{ kind: 'image', png: picture }} height={90} />
							{:else}
								<span class="text-fg-muted">No picture chosen</span>
							{/if}
						</div>
						<div>
							<button type="button" class="button" onclick={() => void choosePicture()} data-signature-pick>
								{picture ? 'Choose another picture…' : 'Choose a picture…'}
							</button>
						</div>
					</div>
				{/if}

				{#if error}
					<p class="text-sm text-danger" role="alert">{error}</p>
				{/if}

				<label class="flex items-start gap-2 text-sm">
					<input type="checkbox" class="mt-0.5" bind:checked={keep} data-signature-keep />
					<span class="flex flex-col">
						<span>Keep for next time</span>
						<span class="text-fg-muted">Only on this computer, in Lectrix’s own folder.</span>
					</span>
				</label>
				<div class="flex justify-end gap-2">
					<button type="button" class="button" onclick={close}>Cancel</button>
					<button type="submit" class="button button-primary" disabled={!ink || busy} data-signature-done>Done</button>
				</div>
			</form>
		</Dialog.Content>
	</Dialog.Portal>
</Dialog.Root>
