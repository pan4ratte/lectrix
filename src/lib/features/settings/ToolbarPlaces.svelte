<script lang="ts">
	// Where the annotation toolbar is (section 6.6): a picture of the window for each place,
	// one of them chosen. A radio group: one Tab stop, and the arrow keys move and choose.
	import { radioStep } from '#lib/components/radio.ts';

	import { TOOLBAR_PLACES, type ToolbarPlace } from './schema.ts';
	import ToolbarPicture from './ToolbarPicture.svelte';

	interface Props {
		id: string;
		label: string;
		value: ToolbarPlace;
		onchange: (value: ToolbarPlace) => void;
	}

	let { id, label, value, onchange }: Props = $props();

	let group = $state<HTMLElement | null>(null);

	function onKey(event: KeyboardEvent, index: number) {
		const next = radioStep(event.key, index, TOOLBAR_PLACES.length);
		const place = next === null ? undefined : TOOLBAR_PLACES[next];
		if (next === null || !place) return;
		event.preventDefault();
		event.stopPropagation();
		group?.querySelectorAll<HTMLElement>('[role=radio]')[next]?.focus();
		if (place.value !== value) onchange(place.value);
	}
</script>

<div bind:this={group} {id} class="toolbar-places" role="radiogroup" aria-label={label}>
	{#each TOOLBAR_PLACES as p, i (p.value)}
		<button
			type="button"
			class="toolbar-place"
			role="radio"
			aria-checked={p.value === value}
			tabindex={p.value === value ? 0 : -1}
			data-place={p.value}
			onclick={() => {
				if (p.value !== value) onchange(p.value);
			}}
			onkeydown={(e) => onKey(e, i)}
		>
			<span class="toolbar-picture"><ToolbarPicture place={p.value} /></span>
			{p.label}
		</button>
	{/each}
</div>
