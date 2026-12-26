<script lang="ts">
	// A signature's state as an icon: its shape says it as well as its colour.
	import { ShieldAlert, ShieldCheck, ShieldX } from '@lucide/svelte';

	import type { Tone } from './signatures.ts';

	let { tone, size = 16, class: extra = '' }: { tone: Tone; size?: number; class?: string } = $props();

	const Icon = $derived({ good: ShieldCheck, caution: ShieldAlert, bad: ShieldX }[tone]);
	const color = $derived({ good: 'text-success', caution: 'text-caution', bad: 'text-danger' }[tone]);
</script>

<Icon {size} aria-hidden="true" class={['shrink-0', color, extra]} />
