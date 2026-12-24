<script lang="ts">
	// How e-books are laid out (section 6.16): the page, its margins and the size of the text.
	// In the Create view's settings, and in the dialog that inserts files into a document
	// (section 6.7).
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

<div class="option-fields">
	<div class="option-field option-wide">
		<span class="option-label" aria-hidden="true">Page</span>
		<Dropdown
			value={settings.bookPage}
			label="E-book page"
			options={BOOK_PAGES}
			onchange={(bookPage: BookPage) =>
				onchange({ bookPage, bookMargin: marginForPage(settings.bookPage, bookPage, settings.bookMargin) })}
		/>
	</div>
	{#if settings.bookPage === 'custom'}
		<div class="option-field option-wide">
			<span class="option-label" aria-hidden="true">Size</span>
			<SizeFields
				width={settings.bookWidth}
				height={settings.bookHeight}
				of="E-book page"
				field="book"
				bind:bad={badSize}
				onchange={(side, points) => onchange(side === 'width' ? { bookWidth: points } : { bookHeight: points })}
			/>
		</div>
	{/if}
	<div class="option-field">
		<span class="option-label" aria-hidden="true">Margins</span>
		<Dropdown
			value={margins.value}
			label="E-book margins"
			options={margins.options}
			onchange={(bookMargin: number) => onchange({ bookMargin })}
		/>
	</div>
	<div class="option-field">
		<span class="option-label" aria-hidden="true">Text size</span>
		<Dropdown
			value={sizes.value}
			label="E-book text size"
			options={sizes.options}
			onchange={(textSize: number) => onchange({ textSize })}
		/>
	</div>
</div>
