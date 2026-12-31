import type { LegendItem } from '../keyboard/manager.svelte';

/** Shell-level UI state: which overlay is open, the menu mode, and the Y/N confirm dialog. */
export interface ConfirmRequest {
  title: string;
  message: string;
  /** Which answer Enter selects (NFR-USA-004: the safe default). */
  defaultYes: boolean;
  resolve: (yes: boolean) => void;
}

class ShellUi {
  palette = $state(false);
  help = $state(false);
  calculator = $state(false);
  demoPanel = $state(false);
  feedback = $state(false);
  changeSecret = $state(false);
  /** Menu rail (64 px) when true; expanded (232 px) when false. */
  menuCollapsed = $state(true);
  /** Module whose entries are open (flyout in rail mode, accordion when expanded). */
  openModule = $state<string | null>(null);
  confirmRequest = $state.raw<ConfirmRequest | null>(null);
  /** Snapshot of the active key legend taken when F1 is pressed (the overlay itself is modal). */
  helpItems = $state.raw<LegendItem[]>([]);
  /** Element that had focus when the calculator opened, so Ctrl+Enter can paste into it. */
  calcReturnTo: HTMLElement | null = null;

  anyOverlay(): boolean {
    return (
      this.palette ||
      this.help ||
      this.calculator ||
      this.demoPanel ||
      this.feedback ||
      this.changeSecret ||
      this.confirmRequest !== null
    );
  }

  /** Ask a Y/N question. Resolves true for Yes. */
  confirm(title: string, message: string, defaultYes = false): Promise<boolean> {
    return new Promise((resolve) => {
      this.confirmRequest = {
        title,
        message,
        defaultYes,
        resolve: (yes) => {
          this.confirmRequest = null;
          resolve(yes);
        },
      };
    });
  }

  closeAll(): void {
    this.palette = false;
    this.help = false;
    this.calculator = false;
    this.demoPanel = false;
    this.feedback = false;
    this.changeSecret = false;
    this.openModule = null;
  }
}

export const ui = new ShellUi();

/** Move focus back to the active screen (Esc from the menu, after closing overlays). */
export function focusScreen(): void {
  document.getElementById('screen-area')?.focus();
}
