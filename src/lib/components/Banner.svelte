<script lang="ts">
	// A bar over the pages (docs/spec/notifications.md) for what holds for as long as the document is
	// open: its state in a few stronger words, what that means, and what can be done. Every
	// banner is this one.
	import { Info, TriangleAlert, X } from '@lucide/svelte';
	import type { Snippet } from 'svelte';
	import type { HTMLAttributes } from 'svelte/elements';

	interface Props extends Omit<HTMLAttributes<HTMLDivElement>, 'class' | 'children'> {
		/** Something to know; something that can cost work or trust; something that is wrong. */
		tone?: 'info' | 'caution' | 'danger';
		/** In place of the tone's icon. */
		icon?: Snippet;
		/** What is the case. It ends in a full stop, or in a comma if the text goes on. */
		lead: string;
		/** What it means, or what to do. */
		text?: string;
		/** The main one first. */
		actions?: { label: string; primary?: boolean; run: () => void }[];
		/** The banner can be closed, by a cross at its end. */
		onclose?: () => void;
	}

	let { tone = 'info', icon, lead, text = '', actions = [], onclose, ...rest }: Props = $props();

	const background = $derived({ info: 'bg-info-bg', caution: 'bg-caution-bg', danger: 'bg-danger-bg' }[tone]);
</script>

<div class={['banner', background]} role="status" {...rest}>
	{#if icon}
		{@render icon()}
	{:else if tone === 'info'}
		<Info size={18} aria-hidden="true" class="shrink-0 text-accent" />
	{:else}
		<TriangleAlert size={18} aria-hidden="true" class={['shrink-0', tone === 'caution' ? 'text-caution' : 'text-danger']} />
	{/if}
	<p class="banner-text"><strong>{lead}</strong>{text ? ` ${text}` : ''}</p>
	<div class="banner-actions">
		{#each actions as action (action.label)}
			<button type="button" class={['button button-small', action.primary && 'button-primary']} onclick={action.run}>{action.label}</button>
		{/each}
		{#if onclose}
			<button type="button" class="icon-button banner-close" aria-label="Close" data-tip="Close" onclick={onclose}>
				<X size={16} aria-hidden="true" />
			</button>
		{/if}
	</div>
</div>
