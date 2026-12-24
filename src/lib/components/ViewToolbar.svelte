<script lang="ts">
	// The toolbar of a tool's view (Create, Combine, Compare), in the view bar's place and of
	// its look (section 8.1): its contents centred, wrapping in a narrow window, with room at
	// its ends for the buttons of the view's closed panes (ToolPane.svelte).
	import type { Snippet } from 'svelte';

	import { app } from '#lib/stores/app.svelte.ts';

	import type { ToolPaneId } from './panes.ts';

	interface Props {
		/** The accessible name. */
		label: string;
		/** The view's panes at either side. */
		left?: ToolPaneId;
		right?: ToolPaneId;
		children: Snippet;
	}

	let { label, left, right, children }: Props = $props();
</script>

{#snippet end(pane: ToolPaneId | undefined)}
	{#if pane && !app.toolPanes[pane].open}
		<div class="w-[40px] shrink-0 border-b border-line bg-chrome"></div>
	{/if}
{/snippet}

<div class="flex shrink-0 items-stretch">
	{@render end(left)}
	<div
		class="flex min-h-[40px] min-w-0 flex-1 flex-wrap items-center justify-center gap-1 border-b border-line bg-chrome px-2 py-1 text-sm text-fg-muted"
		role="toolbar"
		aria-label={label}
	>
		{@render children()}
	</div>
	{@render end(right)}
</div>
