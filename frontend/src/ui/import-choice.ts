import { Dialog } from './dialogs';
import { el } from './dom';

const NUMBERED = /^(.*?)\d+\.(png|jpe?g|webp|tiff?|bmp|tga|exr)$/i;

export function hasNumberedRun(paths: string[]): boolean {
  const seen = new Set<string>();
  for (const p of paths) {
    const m = NUMBERED.exec(p);
    if (!m) continue;
    const key = `${m[1]}|${m[2].toLowerCase()}`;
    if (seen.has(key)) return true;
    seen.add(key);
  }
  return false;
}

class SequenceChoice extends Dialog {
  private readonly one: HTMLButtonElement;
  private resolve: ((v: boolean | null) => void) | null = null;
  constructor() {
    super('Numbered Images', 440);
    this.body.appendChild(el('<p class="cv-note">These files are numbered. Import them as one image sequence, or each as a separate still?</p>'));
    this.button('Cancel', 'ghost', () => this.finish(null));
    this.button('Separate Stills', '', () => this.finish(false));
    this.one = this.button('Image Sequence', 'primary', () => this.finish(true));
    this.onClose = () => this.finish(null);
  }
  ask(): Promise<boolean | null> {
    this.open(this.one);
    return new Promise((r) => { this.resolve = r; });
  }
  private finish(v: boolean | null): void {
    const r = this.resolve;
    this.resolve = null;
    if (this.isOpen) this.close();
    r?.(v);
  }
}

let dialog: SequenceChoice | null = null;

export async function sequenceChoice(paths: string[]): Promise<{ sequence?: boolean } | null> {
  if (!hasNumberedRun(paths)) return {};
  dialog ??= new SequenceChoice();
  const one = await dialog.ask();
  return one === null ? null : { sequence: one };
}
