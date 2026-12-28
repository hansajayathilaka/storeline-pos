export type Theme = 'light' | 'dark';

export type TextSize = 'normal' | 'large' | 'xlarge';

const KEY = 'storeline-proto:theme';
const SIZE_KEY = 'storeline-proto:text-size';
export const TEXT_SIZES: TextSize[] = ['normal', 'large', 'xlarge'];

function readSize(): TextSize {
  const v = localStorage.getItem(SIZE_KEY);
  return TEXT_SIZES.find((s) => s === v) ?? 'normal';
}

function read(userCode?: string): Theme {
  const v = (userCode && localStorage.getItem(`${KEY}:${userCode}`)) || localStorage.getItem(KEY);
  return v === 'dark' ? 'dark' : 'light';
}

/** `data-theme` on <html>, stored per user (plan §8); `data-text-size`, stored per device. */
class ThemeStore {
  current = $state<Theme>(read());
  textSize = $state<TextSize>(readSize());
  private userCode: string | undefined;

  constructor() {
    this.apply();
  }

  private apply(): void {
    document.documentElement.dataset.theme = this.current;
    document.documentElement.dataset.textSize = this.textSize;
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

  setTextSize(size: TextSize): void {
    this.textSize = size;
    this.apply();
    localStorage.setItem(SIZE_KEY, size);
  }

  toggle(): void {
    this.set(this.current === 'dark' ? 'light' : 'dark');
  }
}

export const theme = new ThemeStore();
