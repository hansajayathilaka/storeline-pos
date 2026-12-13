/** Reports index cursor (S25). The catalogue itself is static; only the cursor lives in the tab. */
export class ReportsIndexState {
  cursor = $state(0);

  constructor(private readonly saved: Record<string, unknown>) {
    if (typeof saved.cursor === 'number') this.cursor = saved.cursor;
  }

  setCursor(index: number): void {
    this.cursor = index;
    this.saved.cursor = index;
  }
}
