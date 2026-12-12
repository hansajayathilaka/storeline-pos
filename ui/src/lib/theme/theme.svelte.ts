export type Theme = 'light' | 'dark';

const KEY = 'storeline-proto:theme';

function read(userCode?: string): Theme {
  const v = (userCode && localStorage.getItem(`${KEY}:${userCode}`)) || localStorage.getItem(KEY);
  return v === 'dark' ? 'dark' : 'light';
}

/** `data-theme` on <html>; stored per user (plan §8). */
class ThemeStore {
  current = $state<Theme>(read());
  private userCode: string | undefined;

  constructor() {
    this.apply();
  }

  private apply(): void {
    document.documentElement.dataset.theme = this.current;
  }

  forUser(code: string | undefined): void {
    this.userCode = code;
    this.current = read(code);
    this.apply();
  }

  set(theme: Theme): void {
    this.current = theme;
    this.apply();
    localStorage.setItem(KEY, theme);
    if (this.userCode) localStorage.setItem(`${KEY}:${this.userCode}`, theme);
  }

  toggle(): void {
    this.set(this.current === 'dark' ? 'light' : 'dark');
  }
}

export const theme = new ThemeStore();
