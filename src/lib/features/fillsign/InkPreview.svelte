<script lang="ts">
	// A signature or initials as they will be put on the page, `height` CSS pixels high: the
	// strokes drawn, the picture, or the name in its font. In the Sign menu, the dialog and
	// under the pointer while one is placed.
	import type { SignatureInkInput } from '#lib/ipc/index.ts';

	import { strokesPath } from './fillsign.ts';
	import { aspectOf, typedFontSize } from './signatures.svelte.ts';

	let { ink, height, color = 'currentColor' }: { ink: SignatureInkInput; height: number; color?: string } = $props();

	const width = $derived(height * aspectOf(ink));
</script>

{#if ink.kind === 'strokes'}
	<svg
		viewBox="0 0 {ink.width} {ink.height}"
		width={width}
		height={height}
		fill="none"
		stroke={color}
		stroke-width={ink.pen}
		stroke-linecap="round"
		stroke-linejoin="round"
		aria-hidden="true"
	>
		<path d={strokesPath(ink.lines)} />
	</svg>
{:else if ink.kind === 'image'}
	<img src="data:image/png;base64,{ink.png}" alt="" style:height="{height}px" style:width="{width}px" draggable="false" />
{:else}
	<span
		class="block whitespace-nowrap"
		style:font-family={ink.font ? `"${ink.font.replace(/"/g, '')}", cursive` : 'serif'}
		style:font-size="{typedFontSize(ink.font, height)}px"
		style:line-height="{height}px"
		style:color={color}
		aria-hidden="true">{ink.text}</span
	>
{/if}
