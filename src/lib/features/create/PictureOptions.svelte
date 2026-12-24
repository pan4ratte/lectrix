<script lang="ts" generics="T extends string">
	// How pictures are made into pages (section 6.16): at their own size or fitted on paper,
	// picked from two drawings, with the paper and the margins, and how good their images are
	// kept. In the Create view's settings, and in the dialog that inserts pictures into a
	// document (section 6.7), whose papers begin with that of the page they go after.
	import Dropdown from '#lib/components/Dropdown.svelte';
	import Segmented from '#lib/components/Segmented.svelte';
	import type { CreateQuality, CreateSettings } from '#lib/ipc/index.ts';

	import { QUALITIES, marginOptions } from './options.ts';
	import SizeFields from './SizeFields.svelte';

	interface Props {
		settings: CreateSettings;
		/** The paper picked, of `papers`; `custom` is the size typed. */
		paper: T;
		papers: readonly { value: T; label: string }[];
		onchange: (next: Partial<CreateSettings>) => void;
		onpaper: (paper: T) => void;
		/** A custom size was typed that can't be used (the field says what it may be). */
		badSize?: boolean;
	}

	let { settings, paper, papers, onchange, onpaper, badSize = $bindable(false) }: Props = $props();

	const PAGE_SIZES = [
		{ value: 'picture', label: 'Same as picture' },
		{ value: 'paper', label: 'Fit on paper' }
	] as const;

	const id = $props.id();
	const locale = typeof navigator === 'undefined' ? 'en-US' : navigator.language;
	const margins = $derived(marginOptions(locale, settings.margin));
	const qualityDetail = $derived(QUALITIES.find((q) => q.value === settings.quality)?.detail ?? '');
</script>

<div class="option-fields">
	<div class="option-wide grid grid-cols-2 gap-[8px]" role="radiogroup" aria-label="Size of the pages">
		{#each PAGE_SIZES as size (size.value)}
			<label class="choice-tile">
				<input
					class="sr-only"
					type="radio"
					name="{id}-page-size"
					checked={settings.pageSize === size.value}
					onchange={() => onchange({ pageSize: size.value })}
				/>
				<!-- The picture as the page, or on one. -->
				<svg width="44" height="36" viewBox="0 0 44 36" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round" aria-hidden="true">
					{#if size.value === 'picture'}
						<rect x="5" y="6" width="34" height="24" rx="2.5" fill="currentColor" fill-opacity="0.12" />
						<path d="M6 26l9-9 7 7 5-5 11 9" />
						<circle cx="29.5" cy="13" r="2.5" />
					{:else}
						<rect x="10" y="2" width="24" height="32" rx="2.5" />
						<rect x="14" y="11" width="16" height="13" rx="1" fill="currentColor" fill-opacity="0.12" />
						<path d="M14.5 21.5l4.5-4.5 3.5 3.5 2.5-2.5 4.5 4" />
					{/if}
				</svg>
				{size.label}
			</label>
		{/each}
	</div>
	{#if settings.pageSize === 'paper'}
		<div class="option-field option-long">
			<span class="option-label" aria-hidden="true">Paper</span>
			<Dropdown value={paper} label="Paper" options={papers} onchange={onpaper} />
		</div>
		{#if paper === 'custom'}
			<div class="option-field option-long">
				<span class="option-label" aria-hidden="true">Size</span>
				<SizeFields
					width={settings.customWidth}
					height={settings.customHeight}
					of="Paper"
					field="create"
					bind:bad={badSize}
					onchange={(side, points) => onchange(side === 'width' ? { customWidth: points } : { customHeight: points })}
				/>
			</div>
		{/if}
		<div class="option-field">
			<span class="option-label" aria-hidden="true">Margins</span>
			<Dropdown
				value={margins.value}
				label="Margins"
				options={margins.options}
				onchange={(margin: number) => onchange({ margin })}
			/>
		</div>
	{/if}
	<div class="option-field option-wide">
		<span class="option-label" id="{id}-quality">Picture quality</span>
		<Segmented
			fill
			value={settings.quality}
			options={QUALITIES}
			labelledby="{id}-quality"
			describedby="{id}-quality-detail"
			onchange={(quality) => onchange({ quality: quality as CreateQuality })}
		/>
		<p id="{id}-quality-detail" class="option-detail">{qualityDetail}</p>
	</div>
</div>
