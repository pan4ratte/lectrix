<script lang="ts">
	// The Combine view (section 6.4): files put together into one PDF, in the view it shares
	// with Create PDF (FilesView.svelte), with the result's bookmarks and page labels as its
	// settings. The result is written to a new file.
	import { FileText, Layers } from '@lucide/svelte';

	import type { CombineState } from './combine.svelte.ts';
	import CopyProgress from './CopyProgress.svelte';
	import FilesView from './FilesView.svelte';
	import OutlineOptions from './OutlineOptions.svelte';

	let { combine }: { combine: CombineState } = $props();
</script>

<FilesView
	{combine}
	name="Combine files"
	colors
	gridLabel="Pages of the combined file"
	icon={Layers}
	heading="Combine PDFs into one"
	hint="Add files, or drop them here. You can reorder, turn and remove pages before combining; the files themselves are not changed."
	done={combine.combinedAs ? `Combined into ${combine.combinedAs}` : null}
	action="Combine…"
	busy={combine.running}
	onaction={() => void combine.combine()}
>
	{#snippet settings()}
		<section class="option-card" aria-labelledby="combine-result-title">
			<h3 class="option-title" id="combine-result-title"><FileText size={16} aria-hidden="true" />Combined PDF</h3>
			<OutlineOptions {combine} noun="file" />
		</section>
		{#if combine.hasConverted}
			<!-- Combine assembles; Create PDF is where pictures and e-books get their pages' options. -->
			<p class="option-note" data-combine-converted>
				Pictures come at their own size, e-books laid out as Create PDF last did. To pick their paper, margins and
				quality, use Create PDF.
			</p>
		{/if}
	{/snippet}
</FilesView>

<CopyProgress
	heading="Combining files"
	progress={combine.running ? combine.progress : null}
	stopping={combine.stopping}
	onstop={() => combine.stop()}
/>
<CopyProgress
	heading="Adding files"
	progress={combine.reading.progress}
	stopping={combine.reading.stopping}
	onstop={() => combine.reading.stop()}
/>
