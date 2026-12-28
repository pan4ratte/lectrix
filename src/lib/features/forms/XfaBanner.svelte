<script lang="ts">
	// Says that the document is a dynamic XFA form (section 6.15): its form exists only in
	// XFA, which Lectrix doesn't draw or fill in, so its pages show what the form's author
	// left for other readers (often a "please wait" page).
	import Banner from '#lib/components/Banner.svelte';
	import type { DocTab } from '#lib/stores/doc.svelte.ts';

	let { tab }: { tab: DocTab } = $props();
</script>

{#if tab.xfa === 'dynamic' && !tab.doc.xfaBannerDismissed}
	<Banner
		lead="Lectrix can’t show or fill in this form,"
		text="a dynamic XFA form. Adobe Acrobat and Reader can. The pages show what its author left for other apps."
		onclose={() => {
			tab.doc.xfaBannerDismissed = true;
			tab.viewer?.focus();
		}}
		data-xfa-banner
	/>
{/if}
