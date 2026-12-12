export interface Toast {
  id: number;
  text: string;
  tone: 'info' | 'success' | 'warning' | 'danger';
}

class ToastStore {
  items = $state<Toast[]>([]);
  private seq = 0;

  show(text: string, tone: Toast['tone'] = 'info', ms = 3500): void {
    const id = ++this.seq;
    this.items = [...this.items, { id, text, tone }];
    setTimeout(() => this.dismiss(id), ms);
  }

  dismiss(id: number): void {
    this.items = this.items.filter((t) => t.id !== id);
  }
}

export const toasts = new ToastStore();
