<script lang="ts">
	// Over a signed document (section 6.17): who signed it, whether it is what they signed,
	// and the way to the details. It also has the signatures checked: when the document
	// opens, and again whenever its file, the trusted certificates or the setting change.
	import { untrack } from 'svelte';

	import Banner from '#lib/components/Banner.svelte';
	import { app } from '#lib/stores/app.svelte.ts';
	import type { DocTab } from '#lib/stores/doc.svelte.ts';

	import { askAgain, checkDocument, checkKey } from './check.svelte.ts';
	import { bannerText, worstTone } from './signatures.ts';
	import ToneIcon from './ToneIcon.svelte';

	let { tab }: { tab: DocTab } = $props();

	const doc = $derived(tab.doc);
	const list = $derived(doc.signatures);
	const tone = $derived(list ? worstTone(list) : 'caution');
	const words = $derived(list ? bannerText(list) : null);
	/** An issuer didn't answer, and may now. */
	const unanswered = $derived(tone === 'caution' && !!list?.some((s) => s.lookup === 'noAnswer'));

	$effect(() => {
		const checked = doc;
		if (!checked.fileFlags.signed) return;
		void checkKey(checked);
		untrack(() => void checkDocument(checked));
	});
</script>

{#if doc.fileFlags.signed && list && list.length > 0 && words && !doc.signatureBannerDismissed}
	<Banner
		tone={tone === 'bad' ? 'danger' : tone === 'caution' ? 'caution' : 'info'}
		lead={words.lead}
		text={words.text}
		actions={[
			...(unanswered ? [{ label: 'Look it up again', run: () => void askAgain(doc) }] : []),
			{ label: 'Show signatures', run: () => app.showPanel('signatures') }
		]}
		onclose={() => {
			doc.signatureBannerDismissed = true;
			tab.viewer?.focus();
		}}
		data-signature-banner={tone}
	>
		{#snippet icon()}<ToneIcon {tone} size={18} />{/snippet}
	</Banner>
{/if}
