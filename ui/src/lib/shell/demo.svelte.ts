import { demoControls } from '../api/client';
import type { DemoState } from '../api/demo';

const FALLBACK: DemoState = { latency: 'normal', printerOffline: false, seedVersion: 0 };

/** Reactive mirror of the mock transport's demo controls (printer status, latency profile). */
class DemoStore {
  state = $state<DemoState>(demoControls?.getState() ?? FALLBACK);

  constructor() {
    demoControls?.onChange((s) => {
      this.state = s;
    });
  }

  set(patch: Partial<Omit<DemoState, 'seedVersion'>>): void {
    demoControls?.setState(patch);
  }
}

export const demo = new DemoStore();
