import { el, q, setClass } from './dom';
import { icon } from './icons';

const MIN = 180;
const MAX = 420;
const DEFAULT = 232;
const HIDE_AT = 120;
const WIDTH_KEY = 'formvfx.homeNav';
const HIDDEN_KEY = 'formvfx.homeNavHidden';

export function homePanel(root: HTMLElement): void {
  const nav = q<HTMLElement>(root, '.cv-home-nav');
  const seam = el(`<div class="cv-home-resizer" role="separator" aria-orientation="vertical" aria-label="Resize the side panel" tabindex="0" aria-valuemin="${MIN}" aria-valuemax="${MAX}" aria-valuenow="${DEFAULT}" title="Drag to resize, double-click to reset"></div>`);
  const hideTab = el<HTMLButtonElement>(`<button class="cv-home-nav-hide" type="button" title="Hide the side panel" aria-label="Hide the side panel">${icon('chevronLeft', 14)}</button>`);
  const showTab = el<HTMLButtonElement>(`<button class="cv-home-nav-show" type="button" title="Show the side panel" aria-label="Show the side panel">${icon('chevronRight', 14)}</button>`);
  nav.after(seam, hideTab, showTab);
  let width = DEFAULT;

  const paint = (w: number): void => {
    width = Math.round(Math.max(MIN, Math.min(MAX, w)));
    root.style.setProperty('--cv-home-nav-w', `${width}px`);
    seam.setAttribute('aria-valuenow', String(width));
  };
  const save = (): void => {
    try {
      localStorage.setItem(WIDTH_KEY, `${width}px`);
      localStorage.setItem(HIDDEN_KEY, root.classList.contains('is-nav-hidden') ? '1' : '0');
    } catch { return; }
  };
  const hide = (on: boolean): void => {
    setClass(root, 'is-nav-hidden', on);
    save();
  };
  try {
    const kept = parseFloat(localStorage.getItem(WIDTH_KEY) ?? '');
    if (Number.isFinite(kept)) paint(kept);
    setClass(root, 'is-nav-hidden', localStorage.getItem(HIDDEN_KEY) === '1');
  } catch { paint(DEFAULT); }

  hideTab.addEventListener('click', () => {
    hide(true);
    showTab.focus({ preventScroll: true });
  });
  showTab.addEventListener('click', () => {
    hide(false);
    hideTab.focus({ preventScroll: true });
  });
  seam.addEventListener('pointerdown', (e) => {
    if (e.button !== 0) return;
    e.preventDefault();
    seam.setPointerCapture(e.pointerId);
    const from = e.clientX;
    const start = width;
    seam.classList.add('is-dragging');
    const end = (): void => {
      seam.classList.remove('is-dragging');
      seam.removeEventListener('pointermove', move);
      seam.removeEventListener('pointerup', end);
      seam.removeEventListener('pointercancel', end);
      save();
    };
    const move = (ev: PointerEvent): void => {
      const w = start + ev.clientX - from;
      if (w >= HIDE_AT) {
        paint(w);
        return;
      }
      paint(start);
      end();
      hide(true);
    };
    seam.addEventListener('pointermove', move);
    seam.addEventListener('pointerup', end);
    seam.addEventListener('pointercancel', end);
  });
  seam.addEventListener('dblclick', () => {
    paint(DEFAULT);
    save();
  });
  seam.addEventListener('keydown', (e) => {
    const step = e.shiftKey ? 32 : 8;
    const to: Record<string, number> = { ArrowRight: width + step, ArrowLeft: width - step, Home: MIN, End: MAX, Enter: DEFAULT };
    if (!(e.key in to)) return;
    e.preventDefault();
    e.stopPropagation();
    paint(to[e.key]);
    save();
  });
}
