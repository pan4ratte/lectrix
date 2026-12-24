<script lang="ts">
	// The Create view (section 6.16): a new PDF of pictures, e-books and PDFs, in the view it
	// shares with Combine files (FilesView.svelte), with the options of the pages pictures and
	// e-books are made into as they are added. The new documents open unsaved.
	import { BookOpen, FileText, Image, ImagePlus } from '@lucide/svelte';

	import SwitchRow from '#lib/components/SwitchRow.svelte';
	import CopyProgress from '#lib/features/merge/CopyProgress.svelte';
	import FilesView from '#lib/features/merge/FilesView.svelte';
	import OutlineOptions from '#lib/features/merge/OutlineOptions.svelte';

	import BookOptions from './BookOptions.svelte';
	import { bookmarkedKinds } from './books.ts';
	import type { CreateState } from './create.svelte.ts';
	import { PAPERS } from './options.ts';
	import PictureOptions from './PictureOptions.svelte';

	let { create }: { create: CreateState } = $props();

	const options = $derived(create.settings);
	const busy = $derived(create.running || create.converting);
</script>

<FilesView
	combine={create}
	name="Create PDF"
	gridLabel="Pages of the new PDF"
	icon={ImagePlus}
	heading="Make a PDF from pictures, e-books and PDFs"
	hint="Add pictures (JPEG, PNG, TIFF, BMP, GIF, JPEG 2000), e-books (EPUB, FB2, MOBI) and PDFs, or drop them here. You can reorder, turn and remove pages before creating; the files themselves are not changed."
	status={create.converting && create.laying.progress === null ? 'Changing the pages…' : null}
	done={create.combinedAs ? `Created ${create.combinedAs}` : null}
	action="Create"
	{busy}
	onaction={() => void create.create()}
>
	{#snippet settings()}
		<!-- (Before any file is there, the pictures' options can be picked for them.) -->
		{#if create.hasPictures || !create.hasBooks}
			<section class="option-card" aria-labelledby="create-pictures-title">
				<h3 class="option-title" id="create-pictures-title"><Image size={16} aria-hidden="true" />Picture pages</h3>
				<PictureOptions
					settings={options}
					paper={options.paper}
					papers={PAPERS}
					onchange={(next) => create.setSettings(next)}
					onpaper={(paper) => create.setSettings({ paper })}
				/>
			</section>
		{/if}
		{#if create.hasBooks}
			<section class="option-card" aria-labelledby="create-books-title" data-book-options>
				<h3 class="option-title" id="create-books-title"><BookOpen size={16} aria-hidden="true" />E-book pages</h3>
				<BookOptions settings={options} onchange={(next) => create.setSettings(next)} />
				{#if create.booksWaiting.length > 0}
					<div class="option-note" aria-live="polite">
						<p>
							{#if create.booksTouched}
								Laying out again undoes your changes to the e-books’ pages: pages you removed come back, and turned and moved ones
								are as they were.
							{:else}
								The e-books’ pages are still as before.
							{/if}
						</p>
						<button type="button" class="button h-[28px] text-[13px]" disabled={busy} onclick={() => void create.layOutBooks()}>
							Lay out again
						</button>
					</div>
				{/if}
			</section>
		{/if}
		<section class="option-card" aria-labelledby="create-result-title">
			<h3 class="option-title" id="create-result-title"><FileText size={16} aria-hidden="true" />New PDF</h3>
			<OutlineOptions combine={create} noun={bookmarkedKinds(create.sources.map((s) => s.kind))} />
			<div class="border-t border-line pt-[12px]">
				<SwitchRow label="One PDF per file" checked={options.perFile} onchange={(perFile) => create.setSettings({ perFile })} />
			</div>
		</section>
	{/snippet}
</FilesView>

<CopyProgress
	heading="Creating a PDF"
	progress={create.running ? create.progress : null}
	stopping={create.stopping}
	onstop={() => create.stop()}
/>
<CopyProgress
	heading="Adding files"
	progress={create.reading.progress}
	stopping={create.reading.stopping}
	onstop={() => create.reading.stop()}
/>
<CopyProgress
	heading="Laying out e-books"
	reading="Making the pages"
	progress={create.laying.progress}
	stopping={create.laying.stopping}
	onstop={() => create.laying.stop()}
/>
