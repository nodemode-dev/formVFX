import type { Ctx } from './ctx';

const inDesktop = (): boolean => typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

let leaving = false;

export function guardWindowClose(ctx: Ctx): void {
  if (!inDesktop()) return;
  void import('@tauri-apps/api/window')
    .then(({ getCurrentWindow }) =>
      getCurrentWindow().onCloseRequested(async (event) => {
        if (leaving) return;
        if (await ctx.keepChanges()) leaving = true;
        else event.preventDefault();
      }),
    )
    .catch((e) => console.warn('[formvfx] close guard unavailable', e));
}

export async function quit(ctx: Ctx): Promise<void> {
  if (!(await ctx.keepChanges())) return;
  leaving = true;
  if (!inDesktop()) {
    window.close();
    return;
  }
  const { getCurrentWindow } = await import('@tauri-apps/api/window');
  await getCurrentWindow().destroy();
}
