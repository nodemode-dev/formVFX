import { anyDialogOpen } from './dialogs';
import { setClass } from './dom';

export interface BarKeys {
  buttons(): HTMLButtonElement[];
  isOpen(): boolean;
  openAt(index: number): void;
  taken(e: KeyboardEvent): boolean;
}

const initial = (b: HTMLElement): string => (b.textContent ?? '').trim().charAt(0).toLowerCase();

export function menubarKeys(bar: BarKeys): void {
  const root = document.documentElement;
  const mac = /Mac/.test(navigator.platform);
  let alone = false;
  let back: HTMLElement | null = null;
  const letters = (on: boolean): void => setClass(root, 'is-menu-mnemonics', on);
  const take = (e: KeyboardEvent): void => {
    e.preventDefault();
    e.stopPropagation();
  };
  const usable = (): boolean => !root.classList.contains('has-native-menus') && bar.buttons().length > 0 && !anyDialogOpen();
  const leave = (): void => {
    if (back?.isConnected && back !== document.body) back.focus();
    else (document.activeElement as HTMLElement | null)?.blur();
    back = null;
  };
  const byLetter = (letter: string): number => bar.buttons().findIndex((b) => initial(b) === letter);

  const onBar = (e: KeyboardEvent, at: number): boolean => {
    const buttons = bar.buttons();
    const go = (i: number): boolean => {
      buttons[(i + buttons.length) % buttons.length].focus();
      return true;
    };
    if (e.key === 'ArrowRight') return go(at + 1);
    if (e.key === 'ArrowLeft') return go(at - 1);
    if (e.key === 'Home') return go(0);
    if (e.key === 'End') return go(-1);
    if (['ArrowDown', 'ArrowUp', 'Enter', ' '].includes(e.key)) {
      bar.openAt(at);
      return true;
    }
    if (e.key === 'Escape') {
      leave();
      return true;
    }
    const hit = e.key.length === 1 ? byLetter(e.key.toLowerCase()) : -1;
    if (hit >= 0) bar.openAt(hit);
    return hit >= 0;
  };

  document.addEventListener('keydown', (e) => {
    if (e.target instanceof Element && e.target.closest('.xterm')) return;
    if (e.key === 'Alt') {
      if (e.repeat || mac || bar.isOpen() || !usable() || e.ctrlKey || e.metaKey || e.shiftKey) return;
      alone = true;
      letters(true);
      return;
    }
    alone = false;
    if (bar.isOpen() || !usable() || e.ctrlKey || e.metaKey || e.shiftKey) return;
    const at = bar.buttons().findIndex((b) => b === document.activeElement);
    if (at >= 0 && !e.altKey) {
      if (onBar(e, at)) take(e);
      return;
    }
    if (bar.taken(e)) return;
    if (e.key === 'F10' && !e.altKey) {
      take(e);
      bar.openAt(0);
      return;
    }
    if (!e.altKey || mac || !/^Key[A-Z]$/.test(e.code)) return;
    const hit = byLetter(e.code.slice(3).toLowerCase());
    if (hit < 0) return;
    take(e);
    letters(false);
    bar.openAt(hit);
  }, true);
  document.addEventListener('keyup', (e) => {
    if (e.key !== 'Alt') return;
    letters(false);
    if (!alone) return;
    alone = false;
    if (bar.isOpen() || !usable()) return;
    e.preventDefault();
    const from = document.activeElement;
    const buttons = bar.buttons();
    if (from instanceof HTMLElement && !buttons.some((b) => b === from)) back = from;
    buttons[0].focus();
  }, true);
  document.addEventListener('pointerdown', () => { alone = false; }, true);
  window.addEventListener('blur', () => {
    alone = false;
    letters(false);
  });
}
