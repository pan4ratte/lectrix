<script lang="ts">
	// A pane of a tool's view (section 8.1): Create's and Combine's files and settings,
	// Compare's panel, Prepare form's fields. It hides, slides and resizes as the side panes
	// do, with their top row: its panels' tabs, and at its outer end the button that hides it.
	// That button floats at the window's edge and stays there while the pane is closed, over
	// the room the view's toolbar leaves for it (ViewToolbar.svelte), so the pane's container
	// is positioned. Its panels don't move to another pane.
	import { PanelLeft, PanelRight } from '@lucide/svelte';
	import type { Component, Snippet } from 'svelte';

	import { toolMark } from '#lib/features/annotations/toolMark.ts';
	import { app } from '#lib/stores/app.svelte.ts';

	import { TOOL_PANE_LIMITS, type PaneSide, type ToolPaneId } from './panes.ts';
	import SidePane from './SidePane.svelte';

	interface PanelTab {
		id: string;
		label: string;
		icon: Component<{ size?: number; 'aria-hidden'?: boolean | 'true' }>;
		disabled?: boolean;
	}

	interface Props {
		pane: ToolPaneId;
		side: PaneSide;
		/** The pane's accessible name. */
		label: string;
		tabs: readonly PanelTab[];
		/** The panel shown: its tab's id. */
		active: string;
		onpick?: (id: string) => void;
		/** The panel shown. */
		children: Snippet;
	}

	let { pane, side, label, tabs, active, onpick, children }: Props = $props();

	const open = $derived(app.toolPanes[pane].open);
	const toggleName = $derived(`${open ? 'Hide' : 'Show'} ${side} pane`);

	let row: HTMLElement | undefined = $state();

	/** The arrow keys, Home and End move between the tabs and show the one they reach. */
	function onTabKey(event: KeyboardEvent, index: number) {
		const last = tabs.length - 1;
		const to: Record<string, number> = {
			ArrowRight: index === last ? 0 : index + 1,
			ArrowLeft: index === 0 ? last : index - 1,
			Home: 0,
			End: last
		};
		const next = to[event.key];
		if (next === undefined) return;
		event.preventDefault();
		const tab = tabs[next];
		if (!tab || tab.disabled) return;
		onpick?.(tab.id);
		row?.querySelector<HTMLElement>(`[data-tool-tab="${tab.id}"]`)?.focus();
	}
</script>

{#snippet toggle()}
	<div class={['absolute top-[4px] z-20', side === 'left' ? 'left-[4px]' : 'right-[4px]']}>
		<button
			type="button"
			class="icon-button"
			aria-label={toggleName}
			aria-pressed={open}
			data-tip={toggleName}
			onclick={() => app.toggleToolPane(pane)}
		>
			{#if side === 'left'}<PanelLeft size={16} aria-hidden="true" />{:else}<PanelRight size={16} aria-hidden="true" />{/if}
		</button>
	</div>
{/snippet}

{#if side === 'left'}{@render toggle()}{/if}
<SidePane {side} {label} {open} bind:width={app.toolPanes[pane].width} limits={TOOL_PANE_LIMITS[pane]} animate={app.panesRestored}>
	<div class="flex h-[40px] shrink-0 items-center gap-1 border-b border-line px-[4px] select-none">
		{#if side === 'left'}
			<span class="w-[32px] shrink-0" aria-hidden="true"></span>
		{/if}
		<div bind:this={row} class="tool-group flex items-center gap-0.5" role="tablist" aria-label="{label} pane" {@attach toolMark}>
			<span class="tool-mark" aria-hidden="true" hidden></span>
			{#each tabs as tab, i (tab.id)}
				<button
					type="button"
					role="tab"
					class="icon-button tool-button"
					id="{pane}-tab-{tab.id}"
					aria-selected={tab.id === active}
					aria-controls="{pane}-panel"
					aria-label={tab.label}
					data-tip={tab.label}
					data-tool-tab={tab.id}
					tabindex={tab.id === active ? 0 : -1}
					disabled={tab.disabled}
					onclick={() => onpick?.(tab.id)}
					onkeydown={(event) => onTabKey(event, i)}
				>
					<tab.icon size={18} aria-hidden="true" />
				</button>
			{/each}
		</div>
	</div>
	<div id="{pane}-panel" class="flex min-h-0 flex-1 flex-col" role="tabpanel" aria-labelledby="{pane}-tab-{active}">
		{@render children()}
	</div>
</SidePane>
{#if side === 'right'}{@render toggle()}{/if}
