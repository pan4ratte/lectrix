<script lang="ts">
	// Says that the document is a dynamic XFA form (section 6.15): its form exists only in
	// XFA, which Lectrix doesn't draw or fill in, so its pages show what the form's author
	// left for other readers (often a "please wait" page).
	import { Info } from '@lucide/svelte';

	import type { DocTab } from '#lib/stores/doc.svelte.ts';

	let { tab }: { tab: DocTab } = $props();
</script>

{#if tab.xfa === 'dynamic' && !tab.doc.xfaBannerDismissed}
	<div class="flex items-center gap-3 border-b border-line bg-info-bg px-4 py-2" role="status" data-xfa-banner>
		<Info size={16} aria-hidden="true" class="shrink-0" />
		<p class="min-w-0 flex-1">
			This is a dynamic XFA form, which Lectrix can’t show or fill in: the pages show what its author left for apps
			without XFA. Adobe Acrobat and Reader fill it in.
		</p>
		<button type="button" class="button" onclick={() => (tab.doc.xfaBannerDismissed = true)}>Dismiss</button>
	</div>
{/if}
