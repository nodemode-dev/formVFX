import { DOCK_KEY } from './dock-adapter';
import { api } from './engine/client';

const FLAGS = '/api/window/flags';

let seen: boolean | null = null;

function layout(): Record<string, unknown> {
  try {
    const kept: unknown = JSON.parse(localStorage.getItem(DOCK_KEY) ?? 'null');
    return kept && typeof kept === 'object' ? (kept as Record<string, unknown>) : {};
  } catch {
    return {};
  }
}

async function keep(on: boolean): Promise<void> {
  seen = on;
  await api(FLAGS, { method: 'POST', body: JSON.stringify({ dockTour: on }) }).catch(() => undefined);
}

export async function loadDockTour(): Promise<void> {
  try {
    seen = (await api<{ dockTour?: boolean }>(FLAGS)).dockTour === true;
  } catch {
    return;
  }
  if (!seen && layout().seen === true) await keep(true);
}

export function dockTourDue(): boolean {
  if (seen !== false) return false;
  let running = false;
  const watch = new MutationObserver(() => {
    const tour = document.querySelector<HTMLElement>('.ft-tour');
    if (tour && !tour.hidden) running = true;
    else if (running) {
      watch.disconnect();
      void keep(true);
    }
  });
  watch.observe(document.body, { childList: true, subtree: true, attributes: true, attributeFilter: ['hidden'] });
  return true;
}

export async function dockTourAgain(): Promise<void> {
  const { seen: _shown, ...rest } = layout();
  try {
    localStorage.setItem(DOCK_KEY, JSON.stringify(rest));
  } catch {
    return;
  }
  await keep(false);
}
