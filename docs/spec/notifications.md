# 8.6 Notifications, banners and questions

How Lectrix tells the user something, and how to add a new message. Read it before writing one. `src/lib/components/messages.test.ts` checks the rules a machine can check.

## Which one to use

| What there is to say | Use | Code |
| --- | --- | --- |
| Something happened, and work goes on | A **notification** | `app.notify({…})`, or `app.showError(error, …)` for an error from Rust |
| Something holds for as long as the document is open | A **banner** over the pages | `Banner.svelte` |
| Lectrix can't go on without an answer | A **question** | `app.ask({…})` |
| It concerns one field or one panel | A line **beside it** | in the dialog or panel itself |

- If the user can see the result, say nothing. A page that turned needs no notification.
- Ask only when an answer changes what happens. If the change can be undone, make it and offer **Undo** in a notification instead. Deleting pages is the exception, since links and bookmarks go with them.
- Don't say the same thing twice, such as in a banner and a notification at once.

## Words

- **The message** is what happened, in one short sentence: "Deleted 3 pages and 1 bookmark." It should make sense alone.
- **The suggestion** (a notification's second line) is what it means or what to do now, in one or two sentences. Leave it out if there is nothing to add.
- Name the file, the number or the page: "Saved report.pdf", not "File saved".
- Say what to do next in an error, and never show raw error text. The details go to the log.
- Whole sentences end in a full stop. A question's title that is no question has none.
- Curly apostrophes and quotation marks (’ “ ”). "…" ends a button's name when the button asks for more before it acts.

## Notifications

**Kinds.** The kind gives the icon and its colour:

| `kind` | When | Icon |
| --- | --- | --- |
| `done` | What the user asked for is done | Green check |
| `info` | Something to know, or there was nothing to do | Blue "i" |
| `refused` | The document or its settings don't allow it | Yellow lock |
| `error` | It failed | Red "!", on a red background |

**Buttons.** At most two, in `actions`, the likelier first.

- Offer the next step as a button, never as a sentence such as "Undo takes it back" or "File > Unlock…".
- For Undo use `app.undoAction(tab)`. It is offered only while that change is still the last one.
- When a document's security settings refuse something, use `refuseRestricted(tab, message)`, which adds **Unlock…**.

**Time.** A notification stays as long as it takes to read: at least 5 seconds, 12 for an error, 15 with a button, 30 at most. It waits while the pointer or the focus is on it. An error with a button stays until it is closed. No caller sets a time (`lifetime` in `stores/notifications.svelte.ts`).

**Several at once.** At most three show. One with the same `topic` takes the earlier one's place, so give a `topic` to what may come many times in a row ("copied"). Without one, the same message replaces itself.

**Place.** The lower right corner of the pages, 16 px from their edges, clear of the side panes and the floating toolbar. A new view that takes the pages' place marks its content with `{@attach noticeArea}` (`noticePlace.svelte.ts`).

**Look.** `Toasts.svelte` draws every one, and features never style their own. Up to 384 px wide, a short one only as wide as its words; 12 px padding and gaps; an 18 px icon; the message in 14 px medium, the suggestion in 13 px muted; 28 px buttons. It has a thin edge and a deeper shadow than anything else that floats, since it lies over pages that may be white.

## Banners

- One line: the state in a few stronger words (`lead`), then what it means (`text`), then the buttons. In a narrow pane the buttons go below.
- The tone is `info` for something to know, `caution` (yellow) for what can cost work or trust, and `danger` (red) for something wrong.
- At most two buttons, the main one first and filled in the accent if it is what most people will want. The cross comes last, if the banner can be closed.
- Not shown in full screen, except when unsaved work is at stake (the file changed, moved or was deleted).

## Questions

- **Title:** what is being decided, short: "Delete 3 pages?" **Message:** what happens. **Detail,** smaller: what else to know.
- Several documents are listed in `rows`, one on each line, not in a sentence.
- Buttons name what they do ("Discard", "Save"), never "Yes" or "OK". The action comes first and **Cancel** last; macOS puts them in its own order. Esc means `cancel`.
- `danger` (red) is for what deletes something or can't be undone. `primary` is what Enter presses (without one, the first button), so when going ahead breaks something, such as a signature, **Cancel** is the primary one.
- Dialogs with options (Export, Print, Protect…) aren't questions. They keep their layout: Cancel, then the main button at the right.

## News of the app

Updates have their own look and behavior, settled with the user: the update dialog, the note on the start screen and the "Lectrix was updated" notification (`news: true`). See section 6.6. Don't use `news` for anything else, or change these to match the rest.

## Before you finish

1. The message reads well alone, and the words follow the rules above.
2. It has the right kind, and a button for the next step if there is one.
3. The Debug menu shows it (`src/lib/features/debug/`), with the app's own function for its words, so the two can't differ.
4. It was looked at in the light and the dark theme, with a long file name.
5. A test covers its words if they depend on numbers or names.
