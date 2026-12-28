<script lang="ts">
	// Tells the user that the file claims PDF/A and is therefore open for reading only, as
	// Acrobat opens such files, and offers to enable editing (section 5.4). A document certified
	// with no changes allowed (section 6.17) is too, and editing it breaks the signature. A
	// signed version opened from the Signatures panel is for reading only until it is saved.
	import { pdfaName } from '#lib/format.ts';
	import { app } from '#lib/stores/app.svelte.ts';
	import type { DocTab } from '#lib/stores/doc.svelte.ts';

	import Banner from './Banner.svelte';

	let { tab }: { tab: DocTab } = $props();

	const level = $derived(tab.fileFlags.pdfa ? pdfaName(tab.fileFlags.pdfa) : 'PDF/A');

	async function enable() {
		await app.enableEditing(tab);
		// The button goes with the banner: the keyboard carries on in the pages.
		if (!tab.readOnly) tab.viewer?.focus();
	}
</script>

{#if tab.readOnly && tab.untitled}
	<Banner
		lead="Open for reading only."
		text="This is the document as it was signed."
		actions={[{ label: 'Save as…', run: () => void app.saveAs(tab) }]}
		data-version-banner
	/>
{:else if tab.readOnly && tab.fileFlags.editLimit === 1}
	<Banner
		lead="Open for reading only."
		text="This document is certified and allows no changes."
		actions={[{ label: 'Edit anyway…', run: () => void enable() }]}
		data-certified-banner
	/>
{:else if tab.readOnly}
	<Banner
		lead="Open for reading only."
		text="This is a {level} file, and annotations or inserted pages would end that claim."
		actions={[{ label: 'Enable editing', primary: true, run: () => void enable() }]}
		data-pdfa-banner
	/>
{/if}
