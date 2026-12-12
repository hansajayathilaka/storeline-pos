import { session } from '../session/session.svelte';
import { tabs } from './tabs.svelte';

const KEY = 'storeline-proto:feedback';

export interface FeedbackNote {
  at: string;
  user: string;
  screen: string;
  text: string;
}

export function loadFeedback(): FeedbackNote[] {
  try {
    return JSON.parse(localStorage.getItem(KEY) ?? '[]') as FeedbackNote[];
  } catch {
    return [];
  }
}

export function addFeedback(text: string): void {
  const notes = loadFeedback();
  notes.push({
    at: new Date().toISOString(),
    user: session.user?.code ?? '',
    screen: tabs.active?.screen ?? '',
    text: text.trim(),
  });
  localStorage.setItem(KEY, JSON.stringify(notes));
}

/** Download all notes as JSON (plan §7 demo panel). */
export function exportFeedback(): void {
  const blob = new Blob([JSON.stringify(loadFeedback(), null, 2)], { type: 'application/json' });
  const url = URL.createObjectURL(blob);
  const a = document.createElement('a');
  a.href = url;
  a.download = 'storeline-feedback.json';
  a.click();
  URL.revokeObjectURL(url);
}
