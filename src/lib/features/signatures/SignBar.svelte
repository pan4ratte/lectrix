<script lang="ts">
	// The bar under the view bar while the user says where a signature goes (section 6.17):
	// what to do on the pages, Invisible signature for one that shows nowhere, and Cancel.
	import { EyeOff } from '@lucide/svelte';

	import type { DocTab } from '#lib/stores/doc.svelte.ts';

	import { askToSign, leaveSigning } from './sign.ts';

	let { tab }: { tab: DocTab } = $props();
</script>

<div
	class="flex min-h-[40px] shrink-0 flex-wrap items-center justify-center gap-x-2 gap-y-1 border-b border-line bg-chrome px-2 py-1 text-sm text-fg-muted"
	role="toolbar"
	aria-label="Sign with certificate"
	data-sign-bar
>
	<span role="note">
		{#if tab.flags.canAnnotate}
			Drag a box where your signature goes{#if tab.hasForm}, or click an empty signature field{/if}.
		{:else}
			Click an empty signature field. The document’s security settings allow signing nowhere else.
		{/if}
	</span>
	<span class="mx-1 h-[20px] w-px bg-line" aria-hidden="true"></span>
	<button
		type="button"
		class="bar-button"
		disabled={!tab.flags.canAnnotate}
		data-tip="Sign without showing anything on the pages"
		onclick={() => void askToSign(tab, { kind: 'invisible' }, null)}
		data-sign-invisible
	>
		<EyeOff size={16} aria-hidden="true" />Invisible signature
	</button>
	<span class="mx-1 h-[20px] w-px bg-line" aria-hidden="true"></span>
	<button type="button" class="button h-[28px]" data-tip="Back to reading (Esc)" onclick={() => leaveSigning(tab)}>Cancel</button>
</div>
