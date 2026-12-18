<script lang="ts">
	// One version in What's new: its number and headline, which a click anywhere on them
	// opens to the version's changes, or closes. It starts as `startsOpen` says each time
	// the dialog opens.
	import { ChevronDown } from '@lucide/svelte';
	import { untrack } from 'svelte';
	import { slide } from 'svelte/transition';

	import { motionMs } from '#lib/components/panes.ts';

	import type { Release, Span } from './changelog.ts';

	let { release, startsOpen }: { release: Release; startsOpen: boolean } = $props();

	const id = $props.id();
	let open = $state(untrack(() => startsOpen));
</script>

{#snippet text(line: Span[])}
	{#each line as span, i (i)}
		{#if span.bold}<strong>{span.text}</strong>{:else}{span.text}{/if}
	{/each}
{/snippet}

<section class="whats-new-release">
	<div class="whats-new-release-header">
		<div class="min-w-0 flex-1">
			<h3>
				<!-- It covers the whole header (app.css). -->
				<button
					type="button"
					class="whats-new-toggle"
					aria-expanded={open}
					aria-controls={open ? `${id}-changes` : undefined}
					aria-describedby={release.intro.length ? `${id}-headline` : undefined}
					onclick={() => (open = !open)}
				>
					{release.version ? `Version ${release.version}` : 'Not released yet'}
				</button>
			</h3>
			{#if release.intro.length}
				<div id="{id}-headline">
					{#each release.intro as line, i (i)}
						<p class="whats-new-intro">{@render text(line)}</p>
					{/each}
				</div>
			{/if}
		</div>
		<span class="whats-new-chevron" class:rotate-180={open} aria-hidden="true">
			<ChevronDown size={16} />
		</span>
	</div>
	{#if open}
		<div id="{id}-changes" transition:slide={{ duration: motionMs(140) }}>
			{#each release.sections as section (section.title)}
				<h4>{section.title}</h4>
				<ul>
					{#each section.items as item, i (i)}
						<li>{@render text(item)}</li>
					{/each}
				</ul>
			{/each}
		</div>
	{/if}
</section>
