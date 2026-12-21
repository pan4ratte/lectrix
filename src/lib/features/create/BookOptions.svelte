<script lang="ts">
	// How e-books are laid out (section 6.16): the page, its margins and the size of the text.
	// In the Create view's pane, and in the dialog that inserts files into a document (section
	// 6.7). The text has the size of what is around it.
	import Dropdown from '#lib/components/Dropdown.svelte';
	import type { BookPage, CreateSettings } from '#lib/ipc/index.ts';

	import { BOOK_PAGES, bookMarginOptions, marginForPage, textSizeOptions } from './options.ts';
	import SizeFields from './SizeFields.svelte';

	interface Props {
		settings: CreateSettings;
		onchange: (next: Partial<CreateSettings>) => void;
		/** A custom size was typed that can't be used (the field says what it may be). */
		badSize?: boolean;
	}

	let { settings, onchange, badSize = $bindable(false) }: Props = $props();

	const locale = typeof navigator === 'undefined' ? 'en-US' : navigator.language;
	const margins = $derived(bookMarginOptions(locale, settings.bookMargin));
	const sizes = $derived(textSizeOptions(settings.textSize));
</script>

<div class="grid grid-cols-[auto_1fr] items-center gap-x-2 gap-y-1.5">
	<span aria-hidden="true">Page</span>
	<Dropdown
		class="h-7 min-w-0"
		value={settings.bookPage}
		label="E-book page"
		options={BOOK_PAGES}
		onchange={(bookPage: BookPage) =>
			onchange({ bookPage, bookMargin: marginForPage(settings.bookPage, bookPage, settings.bookMargin) })}
	/>
	{#if settings.bookPage === 'custom'}
		<SizeFields
			width={settings.bookWidth}
			height={settings.bookHeight}
			of="E-book page"
			field="book"
			bind:bad={badSize}
			onchange={(side, points) => onchange(side === 'width' ? { bookWidth: points } : { bookHeight: points })}
		/>
	{/if}
	<span aria-hidden="true">Margins</span>
	<Dropdown
		class="h-7 min-w-0"
		value={margins.value}
		label="E-book margins"
		options={margins.options}
		onchange={(bookMargin: number) => onchange({ bookMargin })}
	/>
	<span aria-hidden="true">Text size</span>
	<Dropdown
		class="h-7 min-w-0"
		value={sizes.value}
		label="E-book text size"
		options={sizes.options}
		onchange={(textSize: number) => onchange({ textSize })}
	/>
</div>
