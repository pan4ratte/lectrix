<script lang="ts">
	// A setting that is one of a set (a quick tool, a website, a kind of motion): a tick box
	// with its name, and its icon where it has one, in a grid with the others (section 6.6).
	import { Check } from '@lucide/svelte';
	import { Checkbox } from 'bits-ui';

	import type { Draft, SettingRow } from './schema.ts';

	interface Props {
		row: Extract<SettingRow, { kind: 'switch' }>;
		draft: Draft;
		commit: () => void;
	}

	let { row, draft, commit }: Props = $props();

	const disabled = $derived(row.disabled?.(draft) ?? false);
</script>

<label class="setting-tick" data-disabled={disabled ? '' : undefined}>
	<Checkbox.Root
		id="setting-{row.id}"
		class="checkbox"
		{disabled}
		checked={row.read(draft)}
		onCheckedChange={(on) => {
			row.write(draft, on === true);
			commit();
		}}
	>
		{#snippet children({ checked })}
			{#if checked}<Check size={14} aria-hidden="true" />{/if}
		{/snippet}
	</Checkbox.Root>
	{#if row.icon}
		<span class="setting-tick-icon"><row.icon size={16} aria-hidden="true" /></span>
	{/if}
	{row.label}
</label>
