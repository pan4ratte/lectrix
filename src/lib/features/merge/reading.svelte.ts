// The files of an insertion being read (section 6.7): pictures are made into pages before
// the dialog can ask about them, which takes a while for many or large ones. How far shows
// only once it has taken a moment, so that a file or two opens the dialog at once.

import type { MergeProgress } from '#lib/ipc/index.ts';

/** How long files are read before it shows, ms. */
export const SHOWN_AFTER = 300;

export class InsertReading {
	/** What to show; null while nothing is read, or not for long yet. */
	progress = $state<MergeProgress | null>(null);
	stopping = $state(false);

	private latest: MergeProgress | null = null;
	private timer: ReturnType<typeof setTimeout> | undefined;

	/** `cancel` stops the reading in Rust. */
	constructor(private readonly cancel: () => void) {}

	report(progress: MergeProgress) {
		// (The threads that read may report out of order.)
		if (this.latest && progress.done < this.latest.done) return;
		this.latest = progress;
		if (this.progress) this.progress = progress;
		else this.timer ??= setTimeout(() => (this.progress = this.latest), SHOWN_AFTER);
	}

	stop() {
		if (this.stopping) return;
		this.stopping = true;
		this.cancel();
	}

	/** The files are read, or given up. Returns whether the user stopped it: what was
	 * opened is then not to be used. */
	end(): boolean {
		const stopped = this.stopping;
		clearTimeout(this.timer);
		this.timer = undefined;
		this.latest = null;
		this.progress = null;
		this.stopping = false;
		return stopped;
	}
}
