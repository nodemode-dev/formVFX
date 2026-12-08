import type { P } from './geom';

export interface SnapPoints {
  x: number[];
  y: number[];
}

export interface SnapHit {
  x: number | null;
  y: number | null;
}

function edges(quads: Array<P[]>, out: SnapPoints): void {
  for (const q of quads) {
    if (!q.length) continue;
    const xs = q.map((p) => p[0]);
    const ys = q.map((p) => p[1]);
    const [x0, x1, y0, y1] = [Math.min(...xs), Math.max(...xs), Math.min(...ys), Math.max(...ys)];
    out.x.push(x0, (x0 + x1) / 2, x1);
    out.y.push(y0, (y0 + y1) / 2, y1);
  }
}

/** The points of the layers being moved that snap: the edges and centre of their combined bounds, and each anchor. */
export function movingPoints(quads: Array<P[]>, anchors: P[]): SnapPoints {
  const all = quads.flat();
  const out: SnapPoints = { x: [], y: [] };
  if (all.length) edges([all], out);
  for (const a of anchors) {
    out.x.push(a[0]);
    out.y.push(a[1]);
  }
  return out;
}

/** What a moving layer snaps to: the composition's edges and centre, every other layer's edges and centre, and the guides. */
export function snapTargets(width: number, height: number, others: Array<P[]>, guides: Array<{ vertical: boolean; position: number }>): SnapPoints {
  const out: SnapPoints = { x: [0, width / 2, width], y: [0, height / 2, height] };
  edges(others, out);
  for (const g of guides) (g.vertical ? out.x : out.y).push(g.position);
  return out;
}

function axis(points: number[], targets: number[], d: number, tol: number): [number, number | null] {
  let best = tol;
  let hit: number | null = null;
  let shift = 0;
  for (const p of points) {
    for (const t of targets) {
      const gap = Math.abs(p + d - t);
      if (gap <= best) {
        best = gap;
        hit = t;
        shift = t - (p + d);
      }
    }
  }
  return [d + shift, hit];
}

/** Moves the delta onto the nearest target within `tol` (comp pixels) on each axis independently. */
export function snapMove(points: SnapPoints, delta: P, targets: SnapPoints, tol: number): { delta: P; hit: SnapHit } {
  const [dx, x] = axis(points.x, targets.x, delta[0], tol);
  const [dy, y] = axis(points.y, targets.y, delta[1], tol);
  return { delta: [dx, dy], hit: { x, y } };
}
