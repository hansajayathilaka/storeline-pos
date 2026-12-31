const KEY = 'storeline-proto:comments-on';

/** A shipped app sends nothing out of the shop until somebody switches the comments on. */
const ON_BY_DEFAULT = import.meta.env.VITE_PROTOTYPE !== 'false';

/**
 * Whether the feedback comments show on this device (Settings, General tab). Kept apart from the
 * comment store so the Settings screen does not load it.
 */
class CommentsSwitch {
  on = $state((localStorage.getItem(KEY) ?? String(ON_BY_DEFAULT)) === 'true');

  set(on: boolean): void {
    this.on = on;
    localStorage.setItem(KEY, String(on));
  }
}

export const commentsSwitch = new CommentsSwitch();
