<script lang="ts">
	// The mark before a menu item that is on, or the room for it while the item is off, so
	// the labels of a menu line up: Lucide's check, as in the app's dropdowns.
	import { Check } from '@lucide/svelte';

	let { checked }: { checked: boolean } = $props();
</script>

<span class="inline-flex w-4 shrink-0 items-center" aria-hidden="true">
	{#if checked}<Check size={14} />{/if}
</span>
