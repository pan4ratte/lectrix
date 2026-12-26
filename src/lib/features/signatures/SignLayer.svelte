<script lang="ts">
	// One page while the user says where a signature goes (section 6.17), in the page's turned
	// layer: a drag draws its box, a click puts one of the usual size there. The box stays
	// while the dialog is open. The page's empty signature fields lie over this layer.
	import { unturnPoint } from '#lib/features/annotations/geometry.ts';
	import type { Rotation } from '#lib/features/viewer/layout.ts';
	import { app } from '#lib/stores/app.svelte.ts';
	import type { DocTab } from '#lib/stores/doc.svelte.ts';

	import { askToSign } from './sign.ts';
	import { signatureBox, type Box } from './signing.ts';

	interface Props {
		tab: DocTab;
		index: number;
		/** CSS pixels per page point. */
		k: number;
		/** How far the page is turned on screen. */
		rotation: Rotation;
		width: number;
		height: number;
	}

	let { tab, index, k, rotation, width, height }: Props = $props();

	let layer: HTMLElement | undefined = $state();
	let start = $state.raw<[number, number] | null>(null);
	let dragged = $state.raw<Box | null>(null);

	const asked = $derived(app.signRequest?.tab === tab ? app.signRequest.place : null);
	const box = $derived(dragged ?? (asked?.kind === 'box' && asked.page === index ? asked.rect : null));

	function pointAt(event: PointerEvent): [number, number] {
		const page = layer?.closest('.page');
		if (!page) return [0, 0];
		const r = page.getBoundingClientRect();
		const [x, y] = unturnPoint((event.clientX - r.left) / k, (event.clientY - r.top) / k, rotation, width, height);
		return [Math.min(width, Math.max(0, x)), Math.min(height, Math.max(0, y))];
	}

	function onDown(event: PointerEvent) {
		if (event.button !== 0 || !tab.flags.canAnnotate) return;
		event.preventDefault();
		event.stopPropagation();
		layer?.setPointerCapture(event.pointerId);
		tab.viewer?.focus();
		start = pointAt(event);
	}

	function onMove(event: PointerEvent) {
		if (!start) return;
		const [x, y] = pointAt(event);
		dragged = [Math.min(start[0], x), Math.min(start[1], y), Math.max(start[0], x), Math.max(start[1], y)];
	}

	function onUp(event: PointerEvent) {
		if (!start) return;
		const [x, y] = pointAt(event);
		const rect = signatureBox(...start, x, y, width, height);
		start = null;
		dragged = null;
		layer?.releasePointerCapture(event.pointerId);
		void askToSign(tab, { kind: 'box', page: index, rect }, [rect[2] - rect[0], rect[3] - rect[1]]);
	}

	function onCancel() {
		start = null;
		dragged = null;
	}
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
	bind:this={layer}
	class="absolute inset-0"
	class:cursor-crosshair={tab.flags.canAnnotate}
	data-sign-layer={index}
	onpointerdown={onDown}
	onpointermove={onMove}
	onpointerup={onUp}
	onpointercancel={onCancel}
>
	{#if box}
		<div
			class="design-field design-field-picked"
			style:left="{box[0] * k}px"
			style:top="{box[1] * k}px"
			style:width="{(box[2] - box[0]) * k}px"
			style:height="{(box[3] - box[1]) * k}px"
			data-sign-box
		></div>
	{/if}
</div>
