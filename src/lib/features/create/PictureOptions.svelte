<script lang="ts" generics="T extends string">
	// How pictures are made into pages (section 6.16): at their own size or fitted on paper,
	// with the paper and the margins, and how good their images are kept. In the Create
	// view's pane, and in the dialog that inserts pictures into a document (section 6.7),
	// whose papers begin with that of the page they go after. The text has the size of what is
	// around it.
	import Dropdown from '#lib/components/Dropdown.svelte';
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

	const locale = typeof navigator === 'undefined' ? 'en-US' : navigator.language;
	const margins = $derived(marginOptions(locale, settings.margin));
	const qualityDetail = $derived(QUALITIES.find((q) => q.value === settings.quality)?.detail ?? '');
</script>

<label class="flex items-start gap-2">
	<input
		class="mt-0.5"
		type="radio"
		name="create-page-size"
		checked={settings.pageSize === 'picture'}
		onchange={() => onchange({ pageSize: 'picture' })}
	/>
	Same size as the picture
</label>
<label class="flex items-start gap-2">
	<input
		class="mt-0.5"
		type="radio"
		name="create-page-size"
		checked={settings.pageSize === 'paper'}
		onchange={() => onchange({ pageSize: 'paper' })}
	/>
	Fit on paper
</label>
{#if settings.pageSize === 'paper'}
	<div class="ml-6 grid grid-cols-[auto_1fr] items-center gap-x-2 gap-y-1.5">
		<span aria-hidden="true">Paper</span>
		<Dropdown
			class="h-7 min-w-0"
			value={paper}
			label="Paper"
			options={papers}
			onchange={onpaper}
		/>
		{#if paper === 'custom'}
			<SizeFields
				width={settings.customWidth}
				height={settings.customHeight}
				of="Paper"
				field="create"
				bind:bad={badSize}
				onchange={(side, points) => onchange(side === 'width' ? { customWidth: points } : { customHeight: points })}
			/>
		{/if}
		<span aria-hidden="true">Margins</span>
		<Dropdown
			class="h-7 min-w-0"
			value={margins.value}
			label="Margins"
			options={margins.options}
			onchange={(margin: number) => onchange({ margin })}
		/>
	</div>
{/if}
<div class="mt-1.5 grid grid-cols-[auto_1fr] items-center gap-x-2">
	<span aria-hidden="true">Quality</span>
	<Dropdown
		class="h-7 min-w-0"
		value={settings.quality}
		label="Picture quality"
		describedby="create-quality-detail"
		options={QUALITIES}
		onchange={(quality: CreateQuality) => onchange({ quality })}
	/>
</div>
<p id="create-quality-detail" class="text-xs text-fg-muted">{qualityDetail}</p>
