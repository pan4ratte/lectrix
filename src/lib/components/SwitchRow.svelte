<script lang="ts">
	// An option that is on or off, in a card of options: its name, a line on what it means
	// where the name doesn't say, and a switch at the right.
	import Switch from './Switch.svelte';

	interface Props {
		label: string;
		detail?: string;
		checked: boolean;
		onchange: (on: boolean) => void;
		disabled?: boolean;
	}

	let { label, detail, checked, onchange, disabled = false }: Props = $props();

	const id = $props.id();
</script>

<div class={['flex justify-between gap-[12px] text-[13px]', detail ? 'items-start' : 'items-center']}>
	<div class={['flex min-w-0 flex-col gap-[2px]', disabled && 'opacity-45']}>
		<label for={id}>{label}</label>
		{#if detail}
			<span class="option-detail" id="{id}-detail">{detail}</span>
		{/if}
	</div>
	<Switch {id} {checked} {disabled} describedby={detail ? `${id}-detail` : undefined} {onchange} />
</div>
