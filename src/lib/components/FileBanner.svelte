<script lang="ts">
	// Tells the user that another program changed or removed the open file (section 7).
	import { app } from '#lib/stores/app.svelte.ts';
	import type { DocTab } from '#lib/stores/doc.svelte.ts';

	import Banner from './Banner.svelte';

	let { tab }: { tab: DocTab } = $props();

	const saveAs = { label: 'Save as…', primary: true, run: () => void app.saveAs(tab) };

	async function reloadDiscarding() {
		const choice = await app.ask({
			title: 'Discard your changes?',
			message: `Reloading ${tab.name} replaces your unsaved changes with the version on disk.`,
			buttons: [
				{ id: 'reload', label: 'Reload' },
				{ id: 'cancel', label: 'Cancel', primary: true }
			],
			cancel: 'cancel'
		});
		if (choice === 'reload') await app.reload(tab);
	}

	function close() {
		tab.banner = null;
		tab.viewer?.focus();
	}
</script>

{#if tab.banner === 'changedOnDisk'}
	<Banner
		role="alert"
		lead="Another program changed this file."
		text="Reload it to see the changes."
		actions={[{ label: 'Reload', primary: true, run: () => void app.reload(tab) }]}
		onclose={close}
	/>
{:else if tab.banner === 'changedOnDiskDirty'}
	<Banner
		role="alert"
		tone="caution"
		lead="Another program changed this file,"
		text="and you have unsaved changes. Save under a new name to keep both."
		actions={[saveAs, { label: 'Reload…', run: () => void reloadDiscarding() }]}
		onclose={close}
	/>
{:else if tab.banner}
	<Banner role="alert" tone="caution" lead="This file was moved or deleted." text="Save it to keep your copy." actions={[saveAs]} onclose={close} />
{/if}
