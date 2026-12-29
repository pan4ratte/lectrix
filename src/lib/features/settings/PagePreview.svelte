<script lang="ts">
	// A small page beside the visual adjustments of Settings (section 6.6), shown as they say:
	// the dialog covers the documents, so what a slider does is seen here as it moves. Filtered
	// as the pages are (viewer/adjustments.ts, PageView.svelte), its highlight included: that is
	// an annotation, which greyscale leaves its colour and an inverted page keeps yellow.
	import type { PageAdjustments } from '#lib/ipc/index.ts';
	import { PRESET_COLORS } from '#lib/features/annotations/tools.ts';
	import { colourFilter, lightFilter, overlayFilter, pageTone } from '#lib/features/viewer/adjustments.ts';

	let { adjustments }: { adjustments: PageAdjustments } = $props();

	const tone = $derived(pageTone(adjustments));
</script>

<div class="page-preview" aria-hidden="true" data-page-preview>
	<div class="preview-page">
		<div class="preview-layer isolate" style:filter={lightFilter(adjustments)}>
			<div class="preview-layer preview-paper" style:filter={colourFilter(adjustments)}>
				<strong>The Milky Way</strong>
				<p>On a clear, dark night, a band of faint white light runs right across the sky.</p>
				<svg viewBox="0 0 90 46" class="preview-picture">
					<rect width="90" height="46" class="preview-sky" />
					<g transform="rotate(-14 45 23)">
						<ellipse cx="45" cy="23" rx="52" ry="7" class="preview-glow" />
						<ellipse cx="45" cy="23" rx="32" ry="3" class="preview-core" />
					</g>
					<g class="preview-core">
						{#each [[12, 9], [30, 6], [52, 38], [70, 34], [80, 9], [20, 39]] as [cx, cy] (cx)}<circle {cx} {cy} r="0.8" />{/each}
					</g>
				</svg>
				<p>It is our own Galaxy, seen edge-on from inside its disk.</p>
			</div>
			<span
				class={['preview-highlight', adjustments.invert ? 'mix-blend-screen' : 'mix-blend-multiply']}
				style:background={PRESET_COLORS[0]?.value}
				style:filter={overlayFilter(adjustments)}
			></span>
		</div>
		{#if tone !== null}<span class="page-tone" style:opacity={tone}></span>{/if}
	</div>
</div>
