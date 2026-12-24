<script lang="ts">
	// What becomes of the files' bookmarks and page labels in the new PDF: Combine's options
	// (section 6.4), which Create PDF has too (section 6.16).
	import Dropdown from '#lib/components/Dropdown.svelte';
	import type { BookmarkMode, LabelMode } from '#lib/ipc/index.ts';

	import type { CombineState } from './combine.svelte.ts';

	interface Props {
		combine: CombineState;
		/** What the files are, in "One bookmark per file". */
		noun: string;
	}

	let { combine, noun }: Props = $props();

	const BOOKMARK_OPTIONS: { value: BookmarkMode; label: string }[] = [
		{ value: 'nest', label: 'Grouped by file' },
		{ value: 'flat', label: 'As in the files' },
		{ value: 'drop', label: 'No bookmarks' }
	];
	const LABEL_OPTIONS: { value: LabelMode; label: string }[] = [
		{ value: 'keep', label: 'Each page keeps its label' },
		{ value: 'continuous', label: 'Number all pages 1, 2, 3…' },
		{ value: 'none', label: 'No page labels' }
	];

	const id = $props.id();
	/** What the choice of bookmarks means for the files there are. */
	const bookmarkDetail = $derived(
		combine.bookmarks === 'nest'
			? `One bookmark per ${noun}, with its bookmarks inside.`
			: combine.bookmarks === 'flat'
				? `Each ${noun}’s bookmarks as they are, one after another.`
				: ''
	);
</script>

<div class="option-fields">
	<div class="option-field option-wide">
		<span class="option-label" aria-hidden="true">Bookmarks</span>
		<Dropdown
			bind:value={combine.bookmarks}
			label="Bookmarks"
			options={BOOKMARK_OPTIONS}
			describedby={bookmarkDetail ? `${id}-bookmarks` : undefined}
		/>
		{#if bookmarkDetail}
			<p class="option-detail" id="{id}-bookmarks">{bookmarkDetail}</p>
		{/if}
	</div>
	<div class="option-field option-wide">
		<span class="option-label" aria-hidden="true">Page labels</span>
		<Dropdown bind:value={combine.labels} label="Page labels" options={LABEL_OPTIONS} />
	</div>
</div>
