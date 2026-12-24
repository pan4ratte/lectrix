<script lang="ts">
	// A page size typed as its two sides, in the system's unit (section 6.16): for pictures'
	// paper and for e-books' pages. A side that can't be used stays as typed, and the line
	// under the fields says what it may be.
	import { parseSize, sizeLimitsText, sizeText, sizeUnit } from './options.ts';

	interface Props {
		/** The sides, in points. */
		width: number;
		height: number;
		/** What it is the size of: "Paper". */
		of: string;
		/** Marks the fields for tests: `data-size-field="create-width"`. */
		field: string;
		onchange: (side: 'width' | 'height', points: number) => void;
		/** A side was typed that can't be used. */
		bad?: boolean;
	}

	let { width, height, of, field, onchange, bad = $bindable(false) }: Props = $props();

	const locale = typeof navigator === 'undefined' ? 'en-US' : navigator.language;
	const unit = sizeUnit(locale) === 'in' ? 'inches' : 'millimetres';
	const id = $props.id();

	/** A side that was typed but isn't a size Lectrix takes: which, and the text. */
	let wrong = $state<{ side: 'width' | 'height'; text: string } | null>(null);

	$effect(() => {
		bad = wrong !== null;
		// (The fields may go while one is wrong: another size was picked.)
		return () => {
			bad = false;
		};
	});

	/** Takes a side typed in its field, or says what it may be. */
	function set(side: 'width' | 'height', now: number, input: HTMLInputElement) {
		const points = parseSize(input.value, locale);
		if (points === null) {
			wrong = { side, text: input.value };
			return;
		}
		wrong = null;
		input.value = sizeText(points, locale);
		if (Math.abs(points - now) >= 0.01) onchange(side, points);
	}

	function enterSends(event: KeyboardEvent) {
		if (event.key !== 'Enter') return;
		// (In a dialog, Enter takes the size; it doesn't send the dialog too. The event has to
		// bubble: Svelte listens for it further up.)
		event.preventDefault();
		(event.currentTarget as HTMLInputElement).dispatchEvent(new Event('change', { bubbles: true }));
	}
</script>

{#snippet sideField(side: 'width' | 'height', points: number)}
	{#key points}
		<input
			class="field h-7 w-16 min-w-0 tabular-nums"
			inputmode="decimal"
			value={wrong?.side === side ? wrong.text : sizeText(points, locale)}
			aria-label="{of} {side}, in {unit}"
			aria-invalid={wrong?.side === side}
			aria-describedby={wrong ? `${id}-problem` : undefined}
			data-size-field="{field}-{side}"
			onchange={(e) => set(side, points, e.currentTarget)}
			onkeydown={enterSends}
		/>
	{/key}
{/snippet}

<div class="flex min-w-0 flex-col gap-[6px]">
	<div class="flex min-w-0 items-center gap-1.5">
		{@render sideField('width', width)}
		<span aria-hidden="true">×</span>
		{@render sideField('height', height)}
		<span>{sizeUnit(locale)}</span>
	</div>
	{#if wrong}
		<p id="{id}-problem" class="text-xs text-danger" role="alert">{sizeLimitsText(locale)}</p>
	{/if}
</div>
