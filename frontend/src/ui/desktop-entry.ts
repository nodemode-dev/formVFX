import { toast } from './toast';

export interface EntryStatus { outcome: string; appimage: boolean; enabled: boolean; path: string }

let known: EntryStatus | null = null;

const inDesktop = (): boolean => typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

async function ask(cmd: string, args?: Record<string, unknown>): Promise<EntryStatus | null> {
  if (!inDesktop()) return null;
  try {
    const { invoke } = await import('@tauri-apps/api/core');
    known = await invoke<EntryStatus>(cmd, args);
  } catch {
    return known;
  }
  return known;
}

export const entryKnown = (): EntryStatus | null => known;

export const setEntry = (on: boolean): Promise<EntryStatus | null> => ask('desktop_entry_set', { on });

export async function announceEntry(): Promise<void> {
  const status = await ask('desktop_entry_status');
  if (status?.outcome !== 'added') return;
  toast('FormVFX was added to your applications menu. You can remove it now or turn this off at any time in Settings.', 'info', { label: 'Remove', run: () => void setEntry(false) });
}
