/** Prototype-only controls exposed by the mock transport to the demo panel (plan §7). */
export type LatencyProfile = 'zero' | 'normal' | 'slow';

export interface DemoState {
  latency: LatencyProfile;
  printerOffline: boolean;
  seedVersion: number;
}

export interface DemoControls {
  getState(): DemoState;
  setState(patch: Partial<Omit<DemoState, 'seedVersion'>>): void;
  /** Wipe the persisted snapshot and rebuild from the seed. */
  reset(): void;
  onChange(cb: (s: DemoState) => void): () => void;
}
