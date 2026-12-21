<script lang="ts" generics="T extends string">
	// How pictures are made into pages (section 6.16): at their own size or fitted on paper,
	// with the paper and the margins, and how good their images are kept. In the Create
	// view's pane, and in the dialog that inserts pictures into a document (section 6.7),
	// whose papers begin with that of the page they go after. The text has the size of what is
	// around it.
	import Dropdown from '#lib/components/Dropdown.svelte';
	import type { CreateQuality, CreateSettings } from '#lib/ipc/index.ts';

	import { QUALITIES, marginOptions, parseSize, sizeLimitsText, sizeText, sizeUnit } from './options.ts';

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

	/** A custom side that was typed but isn't a size Lectrix takes: which, and the text. */
	let badSide = $state<{ side: 'customWidth' | 'customHeight'; text: string } | null>(null);

	$effect(() => {
		badSize = badSide !== null && settings.pageSize === 'paper' && paper === 'custom';
	});

	/** Takes a custom side typed in the field, or says what it may be. */
	function setSide(side: 'customWidth' | 'customHeight', input: HTMLInputElement) {
		const points = parseSize(input.value, locale);
		if (points === null) {
			badSide = { side, text: input.value };
			return;
		}
		badSide = null;
		input.value = sizeText(points, locale);
		if (Math.abs(points - settings[side]) >= 0.01) onchange({ [side]: points });
	}

	function enterSends(event: KeyboardEvent) {
		if (event.key !== 'Enter') return;
		// (In a dialog, Enter takes the size; it doesn't send the dialog too. The event has to
		// bubble: Svelte listens for it further up.)
		event.preventDefault();
		(event.currentTarget as HTMLInputElement).dispatchEvent(new Event('change', { bubbles: true }));
	}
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
			onchange={(picked: T) => {
				badSide = null;
				onpaper(picked);
			}}
		/>
		{#if paper === 'custom'}
			<span aria-hidden="true">Size</span>
			<div class="flex min-w-0 items-center gap-1.5">
				{#key settings.customWidth}
					<input
						class="field h-7 w-16 min-w-0 tabular-nums"
						inputmode="decimal"
						value={badSide?.side === 'customWidth' ? badSide.text : sizeText(settings.customWidth, locale)}
						aria-label="Paper width, in {sizeUnit(locale) === 'in' ? 'inches' : 'millimetres'}"
						aria-invalid={badSide?.side === 'customWidth'}
						aria-describedby={badSide ? 'create-size-problem' : undefined}
						data-create-width
						onchange={(e) => setSide('customWidth', e.currentTarget)}
						onkeydown={enterSends}
					/>
				{/key}
				<span aria-hidden="true">×</span>
				{#key settings.customHeight}
					<input
						class="field h-7 w-16 min-w-0 tabular-nums"
						inputmode="decimal"
						value={badSide?.side === 'customHeight' ? badSide.text : sizeText(settings.customHeight, locale)}
						aria-label="Paper height, in {sizeUnit(locale) === 'in' ? 'inches' : 'millimetres'}"
						aria-invalid={badSide?.side === 'customHeight'}
						aria-describedby={badSide ? 'create-size-problem' : undefined}
						data-create-height
						onchange={(e) => setSide('customHeight', e.currentTarget)}
						onkeydown={enterSends}
					/>
				{/key}
				<span>{sizeUnit(locale)}</span>
			</div>
			{#if badSide}
				<p id="create-size-problem" class="col-start-2 text-xs text-danger" role="alert">{sizeLimitsText(locale)}</p>
			{/if}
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
