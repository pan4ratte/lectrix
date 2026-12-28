// What is said after pages are deleted (section 6.7), for the grid and the Debug menu.

import type { DeleteReport } from '#lib/ipc/index.ts';
import { app } from '#lib/stores/app.svelte.ts';
import type { ToastAction } from '#lib/stores/notifications.svelte.ts';

import { deletedMessage } from './pages.ts';

/** Says how many pages were deleted and what went with them, and offers to take that back
 * (`undo`), or the save that takes them out of the file for good (`saveOptimized`). */
export function notifyDeleted(report: DeleteReport, undo: ToastAction, saveOptimized: () => void) {
	app.notify({
		kind: 'done',
		...deletedMessage(report),
		actions: [undo, { label: 'Save as (optimized)…', run: saveOptimized }]
	});
}
