<script lang="ts">
	// What the search of Settings found (section 6.6), in place of the group shown: the
	// settings by group, each a button that goes to it, with the words found marked.
	import type { Hit, HitGroup } from './search.ts';
	import { marked, words } from './search.ts';

	interface Props {
		query: string;
		groups: readonly HitGroup[];
		ongo: (hit: Hit) => void;
	}

	let { query, groups, ongo }: Props = $props();

	const of = $derived(words(query));
	const count = $derived(groups.reduce((n, g) => n + g.hits.length, 0));
</script>

{#snippet found(text: string)}
	{#each marked(text, of) as part, i (i)}{#if part.hit}<mark class="settings-hit">{part.text}</mark>{:else}{part.text}{/if}{/each}
{/snippet}

<div class="settings-page" data-settings-results>
	<h2 class="settings-heading" role="status">
		{count === 0 ? 'No settings found' : count === 1 ? '1 setting' : `${count} settings`}
	</h2>
	<div class="settings-scroll">
		{#each groups as g (g.id)}
			<section class="settings-section" aria-label={g.label}>
				<h3 class="settings-section-title">{g.label}</h3>
				<div class="setting-card">
					{#each g.hits as hit (JSON.stringify(hit.target))}
						<button type="button" class="settings-result" onclick={() => ongo(hit)}>
							<span class="setting-label">{@render found(hit.label)}</span>
							<span class="setting-note">{hit.section}{#if hit.note}&ensp;·&ensp;{@render found(hit.note)}{/if}</span>
						</button>
					{/each}
				</div>
			</section>
		{:else}
			<p class="setting-note">Try another word, such as “colour”, “link” or “toolbar”.</p>
		{/each}
	</div>
</div>
