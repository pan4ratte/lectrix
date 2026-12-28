// The notifications on screen (docs/spec/notifications.md): what each may hold, how long it
// stays, and how many show at once. How they look and where they are is Toasts.svelte's.

/** What a notification is about, which gives it its icon and colour: something the user
 * asked for is done; something to know; something that isn't allowed; something failed. */
export type ToastKind = 'done' | 'info' | 'refused' | 'error';

export interface ToastAction {
	label: string;
	run: () => void;
	/** Whether the button is of use now; it is not there otherwise. */
	offered?: () => boolean;
}

export interface Toast {
	id: number;
	kind: ToastKind;
	/** What happened, in one short sentence. */
	message: string;
	/** What it means, or what to do now, in a sentence or two. */
	suggestion?: string | null;
	/** What can be done about it: at most two buttons, the likelier first. */
	actions?: readonly [ToastAction] | readonly [ToastAction, ToastAction];
	/** Notifications with the same topic take each other's place. The message, if not given. */
	topic?: string;
	/** News of the app itself (an update): the app's icon and the message in one row, and under
	 * it, as wide as the notification, the suggestion and the action as a link. */
	news?: boolean;
}

export type NewToast = Omit<Toast, 'id'>;

/** How many show at once. */
export const MAX_SHOWN = 3;

/** How long a notification stays, from what there is to read in it, in ms; null: until it is
 * closed (an error with a way out, news of the app). */
export function lifetime(toast: NewToast): number | null {
	if (toast.news || (toast.kind === 'error' && toast.actions)) return null;
	const words = `${toast.message} ${toast.suggestion ?? ''}`.trim().split(/\s+/).length;
	const least = toast.actions ? 15_000 : toast.kind === 'error' ? 12_000 : 5000;
	return Math.min(30_000, Math.max(least, 3000 + words * 400));
}

interface Timer {
	/** What is left of its time, in ms, when it last started or stopped. */
	left: number;
	started: number;
	handle: ReturnType<typeof setTimeout> | null;
}

export class Notifications {
	/** All of them, the newest last; more than show only when each stays until closed. */
	#all = $state<Toast[]>([]);
	#timers = new Map<number, Timer>();
	#held = false;
	#seq = 0;

	/** Those on screen, the newest last. The others wait for room. */
	get shown(): Toast[] {
		return this.#all.slice(-MAX_SHOWN);
	}

	add(toast: NewToast) {
		const topic = toast.topic ?? toast.message;
		const same = this.shown.find((t) => (t.topic ?? t.message) === topic);
		const id = same?.id ?? ++this.#seq;
		const added = { ...toast, id };
		if (same) this.#all = this.#all.map((t) => (t.id === id ? added : t));
		else {
			const waiting = this.#all.filter((t) => (t.topic ?? t.message) !== topic);
			this.#all = [...waiting, added];
		}
		this.#stop(id);
		const ms = lifetime(toast);
		if (ms === null) this.#timers.delete(id);
		else this.#timers.set(id, { left: ms, started: 0, handle: null });
		// No room: the oldest that would go by itself goes now, errors last.
		while (this.#all.length > MAX_SHOWN) {
			const older = this.#all.slice(0, -1);
			const goes = older.find((t) => t.kind !== 'error' && this.#timers.has(t.id));
			if (!goes) break;
			this.#all = this.#all.filter((t) => t !== goes);
		}
		this.#sync();
	}

	dismiss(id: number) {
		this.#all = this.#all.filter((t) => t.id !== id);
		this.#sync();
	}

	clear() {
		this.#all = [];
		this.#sync();
	}

	/** While the pointer or the keyboard focus is on them, none goes by itself. */
	hold(on: boolean) {
		if (on === this.#held) return;
		this.#held = on;
		this.#sync();
	}

	#stop(id: number) {
		const timer = this.#timers.get(id);
		if (!timer?.handle) return;
		clearTimeout(timer.handle);
		timer.handle = null;
		// (Let go of, it stays for another moment at least.)
		timer.left = Math.max(2000, timer.left - (Date.now() - timer.started));
	}

	/** The time runs for those on screen alone, and not while they are held. */
	#sync() {
		const shown = new Set(this.shown.map((t) => t.id));
		const all = new Set(this.#all.map((t) => t.id));
		for (const [id, timer] of this.#timers) {
			if (this.#held || !shown.has(id)) this.#stop(id);
			else if (!timer.handle) {
				timer.started = Date.now();
				timer.handle = setTimeout(() => this.dismiss(id), timer.left);
			}
			if (!all.has(id)) this.#timers.delete(id);
		}
	}
}
