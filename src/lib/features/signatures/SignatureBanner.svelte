<script lang="ts">
	// Over a signed document (section 6.17): who signed it, whether it is what they signed,
	// and the way to the details. It also has the signatures checked: when the document
	// opens, and again whenever its file or the trusted certificates change.
	import { X } from '@lucide/svelte';
	import { untrack } from 'svelte';

	import { app } from '#lib/stores/app.svelte.ts';
	import type { DocTab } from '#lib/stores/doc.svelte.ts';

	import { checkDocument, trust } from './check.svelte.ts';
	import { bannerText, worstTone } from './signatures.ts';
	import ToneIcon from './ToneIcon.svelte';

	let { tab }: { tab: DocTab } = $props();

	const doc = $derived(tab.doc);
	const list = $derived(doc.signatures);
	const tone = $derived(list ? worstTone(list) : 'caution');

	$effect(() => {
		const checked = doc;
		if (!checked.fileFlags.signed) return;
		void checked.fileVersion;
		void trust.version;
		untrack(() => void checkDocument(checked));
	});
</script>

{#if doc.fileFlags.signed && list && list.length > 0 && !doc.signatureBannerDismissed}
	<div
		class={['flex items-center gap-3 border-b border-line px-4 py-2', tone === 'bad' ? 'bg-danger-bg' : 'bg-info-bg']}
		role="status"
		data-signature-banner={tone}
	>
		<ToneIcon {tone} />
		<p class="min-w-0 flex-1">{bannerText(list)}</p>
		<button
			type="button"
			class="button"
			onclick={() => app.showPanel('signatures')}
		>
			Show signatures
		</button>
		<button
			type="button"
			class="icon-button"
			aria-label="Close"
			data-tip="Close"
			onclick={() => {
				doc.signatureBannerDismissed = true;
				tab.viewer?.focus();
			}}
		>
			<X size={16} aria-hidden="true" />
		</button>
	</div>
{/if}
