/**
 * Hilfslinien beim Ziehen: Ein Element rastet an den Kanten und Mitten anderer Elemente ein und an gleichen Abständen,
 * und die Linien dazu werden angezeigt. Reine Rechnung ohne Oberfläche.
 */
import type { Rect } from "./diagrams";

export type Guide =
  /** Eine gemeinsame Linie: senkrecht (`axis: "x"` bei x = pos) oder waagerecht, von `from` bis `to` auf der anderen Achse */
  | { kind: "line"; axis: "x" | "y"; pos: number; from: number; to: number }
  /** Ein Abstand zwischen zwei Elementen, auf der Höhe (oder Breite) `cross` eingezeichnet */
  | { kind: "gap"; axis: "x" | "y"; from: number; to: number; cross: number };

export interface Snap {
  /** Um so viel verschiebt das Einrasten das Element (0, wenn auf dieser Achse nichts einrastet) */
  dx: number;
  dy: number;
  guides: Guide[];
}

type Axis = "x" | "y";

const EPS = 0.6;

const start = (r: Rect, a: Axis) => (a === "x" ? r.x : r.y);
const size = (r: Rect, a: Axis) => (a === "x" ? r.w : r.h);
const end = (r: Rect, a: Axis) => start(r, a) + size(r, a);
const mid = (r: Rect, a: Axis) => start(r, a) + size(r, a) / 2;
const other = (a: Axis): Axis => (a === "x" ? "y" : "x");

/** Überlappen sich zwei Elemente auf der Achse (streng, bloßes Berühren zählt nicht)? */
const overlap = (a: Rect, b: Rect, axis: Axis) => start(a, axis) < end(b, axis) && end(a, axis) > start(b, axis);

/** Die drei Linien eines Elements auf einer Achse: Anfang, Mitte, Ende. */
const lines = (r: Rect, a: Axis) => [start(r, a), mid(r, a), end(r, a)];

interface GapMatch {
  delta: number;
  gaps: { from: number; to: number; cross: number }[];
}

/**
 * Gleiche Abstände auf einer Achse: Liegt `m` zwischen zwei Elementen, rastet es in der Mitte ein; liegt es neben zwei
 * Elementen, rastet es mit demselben Abstand ein, den die beiden haben. Nur Elemente, die in derselben Reihe liegen
 * (auf der anderen Achse überlappen), zählen.
 */
function gapMatch(m: Rect, others: Rect[], axis: Axis, threshold: number): GapMatch | null {
  const cross = other(axis);
  const band = others.filter((o) => overlap(o, m, cross)).sort((a, b) => start(a, axis) - start(b, axis));
  if (band.length === 0) return null;
  const crossMid = mid(m, cross);
  let best: GapMatch | null = null;
  const offer = (target: number, gaps: GapMatch["gaps"]) => {
    const delta = target - start(m, axis);
    if (Math.abs(delta) > threshold) return;
    if (!best || Math.abs(delta) < Math.abs(best.delta)) best = { delta, gaps };
  };

  // Zwischen dem nächsten Element links und rechts
  const left = [...band].reverse().find((o) => end(o, axis) <= start(m, axis) + threshold);
  const right = band.find((o) => start(o, axis) >= end(m, axis) - threshold);
  if (left && right && left !== right) {
    const free = start(right, axis) - end(left, axis) - size(m, axis);
    if (free >= 0) {
      const target = end(left, axis) + free / 2;
      offer(target, [
        { from: end(left, axis), to: target, cross: crossMid },
        { from: target + size(m, axis), to: start(right, axis), cross: crossMid },
      ]);
    }
  }

  // Derselbe Abstand wie zwischen zwei Nachbarn: nach rechts oder links fortgesetzt
  for (let i = 0; i + 1 < band.length; i++) {
    const a = band[i];
    const b = band[i + 1];
    const gap = start(b, axis) - end(a, axis);
    if (gap <= 0) continue;
    const refCross = (mid(a, cross) + mid(b, cross)) / 2;
    if (start(m, axis) >= end(b, axis) - threshold) {
      const target = end(b, axis) + gap;
      offer(target, [
        { from: end(a, axis), to: start(b, axis), cross: refCross },
        { from: end(b, axis), to: target, cross: crossMid },
      ]);
    }
    if (end(m, axis) <= start(a, axis) + threshold) {
      const target = start(a, axis) - gap - size(m, axis);
      offer(target, [
        { from: target + size(m, axis), to: start(a, axis), cross: crossMid },
        { from: end(a, axis), to: start(b, axis), cross: refCross },
      ]);
    }
  }
  return best;
}

/** Wie weit `m` auf einer Achse verschoben werden muss, damit eine seiner Linien auf eine der anderen Elemente fällt. */
function alignDelta(m: Rect, others: Rect[], axis: Axis, threshold: number): number | null {
  let best: number | null = null;
  for (const o of others) {
    for (const mine of lines(m, axis)) {
      for (const theirs of lines(o, axis)) {
        const d = theirs - mine;
        if (Math.abs(d) <= threshold && (best === null || Math.abs(d) < Math.abs(best))) best = d;
      }
    }
  }
  return best;
}

/** Die Hilfslinien für die Lage `m`: gemeinsame Kanten und Mitten sowie gleiche Abstände. */
export function guidesFor(m: Rect, others: Rect[], options: { gaps?: boolean } = {}): Guide[] {
  const out: Guide[] = [];
  for (const axis of ["x", "y"] as const) {
    const cross = other(axis);
    for (const pos of lines(m, axis)) {
      const hits = others.filter((o) => lines(o, axis).some((p) => Math.abs(p - pos) <= EPS));
      if (hits.length === 0) continue;
      out.push({
        kind: "line",
        axis,
        pos,
        from: Math.min(start(m, cross), ...hits.map((h) => start(h, cross))),
        to: Math.max(end(m, cross), ...hits.map((h) => end(h, cross))),
      });
    }
    if (options.gaps !== false) {
      const match = gapMatch(m, others, axis, EPS);
      if (match) for (const g of match.gaps) out.push({ kind: "gap", axis, ...g });
    }
  }
  return out;
}

/**
 * Das Einrasten für ein Element (oder eine Gruppe) an der Lage `m`: um wie viel es verschoben werden soll und welche
 * Linien dann zu zeigen sind. `threshold` ist die Reichweite in Einheiten des Diagramms.
 */
export function snapToOthers(m: Rect, others: Rect[], threshold: number): Snap {
  const deltas: Record<Axis, number> = { x: 0, y: 0 };
  for (const axis of ["x", "y"] as const) {
    const a = alignDelta(m, others, axis, threshold);
    const g = gapMatch(m, others, axis, threshold)?.delta ?? null;
    // Das Näherliegende gewinnt
    if (a !== null && (g === null || Math.abs(a) <= Math.abs(g))) deltas[axis] = a;
    else if (g !== null) deltas[axis] = g;
  }
  const snapped = { ...m, x: m.x + deltas.x, y: m.y + deltas.y };
  return { dx: deltas.x, dy: deltas.y, guides: guidesFor(snapped, others) };
}

/** Rastet einen einzelnen Wert (eine Kante beim Größeränderen) an den Linien der anderen Elemente ein. */
export function snapEdge(value: number, others: Rect[], axis: Axis, threshold: number): number | null {
  let best: number | null = null;
  for (const o of others) {
    for (const p of lines(o, axis)) {
      const d = p - value;
      if (Math.abs(d) <= threshold && (best === null || Math.abs(d) < Math.abs(best))) best = d;
    }
  }
  return best === null ? null : value + best;
}
