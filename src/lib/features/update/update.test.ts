import { beforeEach, describe, expect, it, vi } from 'vitest';

import type { UpdateInfo, UpdateProgress, UpdateReady } from '#lib/ipc/index.ts';

const ipc = vi.hoisted(() => ({
	checkForUpdate: vi.fn<(manual?: boolean) => Promise<UpdateInfo | null>>(),
	downloadUpdate: vi.fn<(onProgress: (p: UpdateProgress) => void) => Promise<UpdateReady>>(),
	cancelUpdateDownload: vi.fn<() => Promise<void>>(async () => {}),
	restartToUpdate: vi.fn<() => Promise<void>>(async () => {})
}));
const setUpdateChecks = vi.hoisted(() => vi.fn<(on: boolean) => Promise<void>>(async () => {}));
const store = vi.hoisted(() => ({
	settings: { checkForUpdates: true },
	showError: vi.fn(),
	notify: vi.fn(),
	quitWith: vi.fn(async (quit: () => Promise<void>) => {
		await quit();
		return true;
	})
}));

vi.mock('#lib/ipc/index.ts', () => ({
	...ipc,
	toAppError: (e: unknown) => e
}));
vi.mock('#lib/features/settings/apply.ts', () => ({ setUpdateChecks }));
vi.mock('#lib/stores/app.svelte.ts', () => ({ app: store }));
vi.mock('@tauri-apps/api/app', () => ({ getVersion: async () => '1.1.0' }));

const { CHECK_EVERY_MS, downloadShare, downloadStatus, update } = await import('./update.svelte.ts');

const info: UpdateInfo = { version: '1.2.0', currentVersion: '1.1.0', notes: null };

beforeEach(() => {
	vi.clearAllMocks();
	update.stage = { kind: 'idle' };
	update.downloaded = null;
	store.settings.checkForUpdates = true;
});

describe('download progress', () => {
	it('shows megabytes, with the total when it is known', () => {
		expect(downloadStatus(null)).toBe('Starting the download…');
		expect(downloadStatus({ downloaded: 3 * 1024 * 1024, total: 12 * 1024 * 1024 })).toBe('3.0 of 12.0 MB');
		expect(downloadStatus({ downloaded: 1572864, total: null })).toBe('1.5 MB downloaded');
		expect(downloadShare({ downloaded: 5, total: 10 })).toBe(0.5);
		expect(downloadShare({ downloaded: 5, total: null })).toBeNull();
	});
});

describe('update dialog', () => {
	it('appears only when a newer release is found', async () => {
		ipc.checkForUpdate.mockResolvedValueOnce(null);
		await update.check();
		expect(update.stage.kind).toBe('idle');
		ipc.checkForUpdate.mockResolvedValueOnce(info);
		await update.check();
		expect(update.stage).toEqual({ kind: 'available', info });
	});

	it('the automatic check leaves the dialog on screen, or a downloaded update, as it is', async () => {
		update.stage = { kind: 'available', info };
		await update.check();
		update.stage = { kind: 'idle' };
		update.downloaded = { info, installed: false };
		await update.check();
		expect(ipc.checkForUpdate).not.toHaveBeenCalled();
		expect(update.stage.kind).toBe('idle');
	});

	it('checks at once, then every hour (Rust asks GitHub once a day)', async () => {
		vi.useFakeTimers();
		try {
			ipc.checkForUpdate.mockResolvedValue(null);
			update.startChecks();
			expect(ipc.checkForUpdate).toHaveBeenCalledTimes(1);
			expect(ipc.checkForUpdate).toHaveBeenLastCalledWith();
			await vi.advanceTimersByTimeAsync(CHECK_EVERY_MS - 1);
			expect(ipc.checkForUpdate).toHaveBeenCalledTimes(1);
			await vi.advanceTimersByTimeAsync(1);
			expect(ipc.checkForUpdate).toHaveBeenCalledTimes(2);
		} finally {
			vi.clearAllTimers();
			vi.useRealTimers();
			ipc.checkForUpdate.mockReset();
		}
	});

	it('Not now hides it without remembering anything', async () => {
		update.stage = { kind: 'available', info };
		update.notNow();
		expect(update.stage.kind).toBe('idle');
		expect(setUpdateChecks).not.toHaveBeenCalled();
	});

	it('the checkbox turns the automatic check off at once, and on again, and the offer stays', async () => {
		ipc.checkForUpdate.mockResolvedValueOnce(info);
		await update.check();
		expect(update.muted).toBe(false);
		expect(update.asked).toBe(false);
		await update.setMuted(true);
		expect(setUpdateChecks).toHaveBeenLastCalledWith(false);
		await update.setMuted(false);
		expect(setUpdateChecks).toHaveBeenLastCalledWith(true);
		expect(update.stage).toEqual({ kind: 'available', info });
	});

	it('the checkbox shows the automatic check is off already, when the user asked', async () => {
		store.settings.checkForUpdates = false;
		ipc.checkForUpdate.mockResolvedValueOnce(info);
		await update.checkNow();
		expect(update.muted).toBe(true);
		expect(update.asked).toBe(true);
	});

	it('downloads with progress, then offers a restart', async () => {
		update.stage = { kind: 'available', info };
		let seen: UpdateProgress | null = null;
		ipc.downloadUpdate.mockImplementationOnce(async (onProgress) => {
			onProgress({ downloaded: 50, total: 100 });
			if (update.stage.kind === 'downloading') seen = update.stage.progress;
			return { installed: false };
		});
		await update.update();
		expect(seen).toEqual({ downloaded: 50, total: 100 });
		expect(update.stage).toEqual({ kind: 'ready', info, installed: false, restarting: false });
		await update.restart();
		expect(store.quitWith).toHaveBeenCalledOnce();
		expect(ipc.restartToUpdate).toHaveBeenCalledOnce();
	});

	it('Esc hides a download, which goes on, and the dialog comes back when it is done', async () => {
		update.stage = { kind: 'available', info };
		let finish = (_: UpdateReady) => {};
		ipc.downloadUpdate.mockImplementationOnce(() => new Promise((done) => (finish = done)));
		const downloading = update.update();
		update.dismiss();
		expect(update.stage.kind).toBe('downloading');
		expect(update.hidden).toBe(true);
		expect(ipc.cancelUpdateDownload).not.toHaveBeenCalled();
		// Check for updates shows how far it is.
		await update.checkNow();
		expect(update.hidden).toBe(false);
		expect(ipc.checkForUpdate).not.toHaveBeenCalled();
		update.dismiss();
		finish({ installed: false });
		await downloading;
		expect(update.hidden).toBe(false);
		expect(update.stage.kind).toBe('ready');
		update.dismiss();
		expect(update.stage.kind).toBe('idle');
	});

	it('a check dropped while it waits says nothing when it ends', async () => {
		let fail = (_: unknown) => {};
		ipc.checkForUpdate.mockImplementationOnce(() => new Promise((_, no) => (fail = no)));
		const checking = update.checkNow();
		expect(update.stage.kind).toBe('checking');
		update.dismiss();
		fail({ message: 'offline', suggestion: null, code: 'general' });
		await checking;
		expect(update.stage.kind).toBe('idle');
		expect(store.showError).not.toHaveBeenCalled();
	});

	it('offers the choices again when the download is stopped, and reports failures', async () => {
		update.stage = { kind: 'available', info };
		ipc.downloadUpdate.mockRejectedValueOnce({ message: 'stopped', suggestion: null, code: 'cancelled' });
		await update.update();
		expect(update.stage).toEqual({ kind: 'available', info });
		expect(store.showError).not.toHaveBeenCalled();

		ipc.downloadUpdate.mockRejectedValueOnce({ message: 'offline', suggestion: null, code: 'general' });
		await update.update();
		expect(update.stage.kind).toBe('idle');
		expect(store.showError).toHaveBeenCalledOnce();
	});

	it('stays ready when the user cancels the restart at a save prompt', async () => {
		update.stage = { kind: 'ready', info, installed: true, restarting: false };
		store.quitWith.mockResolvedValueOnce(false);
		await update.restart();
		expect(update.stage).toEqual({ kind: 'ready', info, installed: true, restarting: false });
	});
});

describe('Help > Check for updates', () => {
	it('asks whatever Settings say, and offers the update it finds', async () => {
		let during = '';
		ipc.checkForUpdate.mockImplementationOnce(async () => {
			during = update.stage.kind;
			return info;
		});
		await update.checkNow();
		expect(ipc.checkForUpdate).toHaveBeenCalledWith(true);
		expect(during).toBe('checking');
		expect(update.stage).toEqual({ kind: 'available', info });
	});

	it('says when this version is the latest', async () => {
		ipc.checkForUpdate.mockResolvedValueOnce(null);
		await update.checkNow();
		expect(update.stage.kind).toBe('idle');
		expect(store.notify).toHaveBeenCalledWith({
			kind: 'info',
			message: 'Lectrix is up to date.',
			suggestion: 'You have the latest version, 1.1.0.'
		});
	});

	it('says why it could not ask', async () => {
		const error = { message: 'Lectrix couldn’t check for updates.', suggestion: 'Check your internet connection.', code: 'general' };
		ipc.checkForUpdate.mockRejectedValueOnce(error);
		await update.checkNow();
		expect(update.stage.kind).toBe('idle');
		expect(store.showError).toHaveBeenCalledWith(error);
	});

	it('leaves the dialog on screen as it is', async () => {
		update.stage = { kind: 'available', info };
		await update.checkNow();
		expect(ipc.checkForUpdate).not.toHaveBeenCalled();
		expect(update.stage).toEqual({ kind: 'available', info });
	});

	it('offers the restart again for an update downloaded and put off', async () => {
		update.stage = { kind: 'available', info };
		ipc.downloadUpdate.mockResolvedValueOnce({ installed: false });
		await update.update();
		update.later();
		await update.checkNow();
		expect(ipc.checkForUpdate).not.toHaveBeenCalled();
		expect(update.stage).toEqual({ kind: 'ready', info, installed: false, restarting: false });
	});
});

describe('rehearsals (Debug menu)', () => {
	const rustCalls = () => Object.values(ipc).reduce((n, f) => n + f.mock.calls.length, 0);

	it('click through every stage without asking Rust', async () => {
		vi.useFakeTimers();
		try {
			update.simulate({ kind: 'available', info });
			const downloading = update.update();
			expect(update.stage.kind).toBe('downloading');
			await vi.advanceTimersByTimeAsync(3100);
			await downloading;
			expect(update.stage).toEqual({ kind: 'ready', info, installed: false, restarting: false });
			expect(update.downloaded).toBeNull();
			await update.restart();
			expect(update.stage.kind).toBe('idle');
			expect(store.notify).toHaveBeenCalledOnce();

			// A download stopped half way offers the choices again; the checkbox changes no setting.
			update.simulate({ kind: 'downloading', info, progress: null, stopping: false });
			await vi.advanceTimersByTimeAsync(500);
			expect(update.stage.kind).toBe('downloading');
			await update.stop();
			await vi.advanceTimersByTimeAsync(0);
			expect(update.stage).toEqual({ kind: 'available', info });
			await update.setMuted(true);
			expect(update.muted).toBe(true);
			update.notNow();
			expect(setUpdateChecks).not.toHaveBeenCalled();
			expect(rustCalls()).toBe(0);
			expect(store.quitWith).not.toHaveBeenCalled();
		} finally {
			vi.clearAllTimers();
			vi.useRealTimers();
		}
	});

	it('another rehearsal, or Clear all, during a download keeps the dialog it shows', async () => {
		vi.useFakeTimers();
		try {
			update.simulate({ kind: 'downloading', info, progress: null, stopping: false });
			await vi.advanceTimersByTimeAsync(500);
			update.simulate({ kind: 'ready', info, installed: false, restarting: false });
			await vi.advanceTimersByTimeAsync(5000);
			expect(update.stage).toEqual({ kind: 'ready', info, installed: false, restarting: false });

			update.simulate({ kind: 'downloading', info, progress: null, stopping: false });
			await vi.advanceTimersByTimeAsync(500);
			update.endRehearsal();
			await vi.advanceTimersByTimeAsync(5000);
			expect(update.stage).toEqual({ kind: 'idle' });
		} finally {
			vi.clearAllTimers();
			vi.useRealTimers();
		}
	});

	it('Clear all leaves a real offer alone', () => {
		update.stage = { kind: 'available', info };
		update.endRehearsal();
		expect(update.stage).toEqual({ kind: 'available', info });
	});

	it('a real check afterwards goes to Rust again', async () => {
		update.simulate({ kind: 'available', info });
		update.notNow();
		ipc.checkForUpdate.mockResolvedValueOnce(info);
		await update.checkNow();
		ipc.downloadUpdate.mockResolvedValueOnce({ installed: true });
		await update.update();
		expect(ipc.downloadUpdate).toHaveBeenCalledOnce();
		expect(update.downloaded).toEqual({ info, installed: true });
	});
});
