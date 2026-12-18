<script lang="ts">
	// A line of the changelog: text with bold, the only formatting it uses.
	import type { Span } from './changelog.ts';

	let { line }: { line: Span[] } = $props();
</script>

{#each line as span, i (i)}
	{#if span.bold}<strong class="font-semibold text-fg-strong">{span.text}</strong>{:else}{span.text}{/if}
{/each}
