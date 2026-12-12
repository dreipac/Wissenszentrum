/** Linien zwischen Elementen: Ankerpunkte, Pfade und Pfeilspitzen. Reine Rechnung ohne Oberfläche. */
import type { ArrowKind, DEdge, DNode, Point, Rect, Side } from "./diagrams";

const NORMAL: Record<Side, Point> = { top: { x: 0, y: -1 }, right: { x: 1, y: 0 }, bottom: { x: 0, y: 1 }, left: { x: -1, y: 0 } };

export const SIDES: Side[] = ["top", "right", "bottom", "left"];

export const centerOf = (n: Rect): Point => ({ x: n.x + n.w / 2, y: n.y + n.h / 2 });

/** Mitte einer Seite: für alle Formen ein Punkt auf dem Rand (bei Ellipse und Raute die Scheitel). */
export function anchorOf(n: Rect, side: Side): Point {
  switch (side) {
    case "top":
      return { x: n.x + n.w / 2, y: n.y };
    case "bottom":
      return { x: n.x + n.w / 2, y: n.y + n.h };
    case "left":
      return { x: n.x, y: n.y + n.h / 2 };
    default:
      return { x: n.x + n.w, y: n.y + n.h / 2 };
  }
}

/** Die Seiten, an denen sich zwei Elemente am besten verbinden, nach der Lage zueinander. */
export function autoSides(a: Rect, b: Rect): [Side, Side] {
  const ca = centerOf(a);
  const cb = centerOf(b);
  const dx = cb.x - ca.x;
  const dy = cb.y - ca.y;
  // Der Abstand in Einheiten der Elementgröße entscheidet, ob die Verbindung seitlich oder oben und unten ansetzt
  const horizontal = Math.abs(dx) / ((a.w + b.w) / 2) >= Math.abs(dy) / ((a.h + b.h) / 2);
  if (horizontal) return dx >= 0 ? ["right", "left"] : ["left", "right"];
  return dy >= 0 ? ["bottom", "top"] : ["top", "bottom"];
}

const dist = (a: Point, b: Point) => Math.hypot(b.x - a.x, b.y - a.y);

const unit = (v: Point): Point => {
  const len = Math.hypot(v.x, v.y) || 1;
  return { x: v.x / len, y: v.y / len };
};

/** Wo ein Strahl von der Mitte des Elements zum Ziel dessen Rand trifft (für gerade Linien ohne feste Seite). */
function boundaryToward(n: DNode, target: Point): Point {
  const c = centerOf(n);
  const dx = target.x - c.x;
  const dy = target.y - c.y;
  if (dx === 0 && dy === 0) return c;
  const hw = n.w / 2;
  const hh = n.h / 2;
  let t: number;
  if (n.shape === "ellipse") t = 1 / Math.sqrt((dx * dx) / (hw * hw) + (dy * dy) / (hh * hh));
  else if (n.shape === "diamond") t = 1 / (Math.abs(dx) / hw + Math.abs(dy) / hh);
  else t = Math.min(dx !== 0 ? hw / Math.abs(dx) : Infinity, dy !== 0 ? hh / Math.abs(dy) : Infinity);
  return { x: c.x + dx * t, y: c.y + dy * t };
}

export interface EdgeGeometry {
  /** SVG-Pfad der Linie */
  d: string;
  /** Anfang und Ende auf dem Rand der Elemente */
  start: Point;
  end: Point;
  /** Blickrichtung an den Enden, nach außen aus der Linie heraus (für die Pfeilspitzen) */
  startDir: Point;
  endDir: Point;
  /** Mitte der Linie für die Beschriftung */
  mid: Point;
}

/** Gerundeter Linienzug durch die Eckpunkte, an jeder Ecke mit Radius `r`. */
function roundedPath(points: Point[], r: number): string {
  if (points.length < 2) return "";
  let d = `M${points[0].x},${points[0].y}`;
  for (let i = 1; i < points.length - 1; i++) {
    const prev = points[i - 1];
    const cur = points[i];
    const next = points[i + 1];
    const rin = Math.min(r, dist(prev, cur) / 2);
    const rout = Math.min(r, dist(cur, next) / 2);
    const a = { x: cur.x + unit({ x: prev.x - cur.x, y: prev.y - cur.y }).x * rin, y: cur.y + unit({ x: prev.x - cur.x, y: prev.y - cur.y }).y * rin };
    const b = { x: cur.x + unit({ x: next.x - cur.x, y: next.y - cur.y }).x * rout, y: cur.y + unit({ x: next.x - cur.x, y: next.y - cur.y }).y * rout };
    d += ` L${a.x},${a.y} Q${cur.x},${cur.y} ${b.x},${b.y}`;
  }
  const last = points[points.length - 1];
  return `${d} L${last.x},${last.y}`;
}

/** Entfernt doppelte und auf einer Geraden liegende Zwischenpunkte. */
function simplify(points: Point[]): Point[] {
  const out: Point[] = [];
  for (const p of points) {
    const prev = out[out.length - 1];
    if (prev && Math.abs(prev.x - p.x) < 0.01 && Math.abs(prev.y - p.y) < 0.01) continue;
    out.push(p);
  }
  for (let i = out.length - 2; i > 0; i--) {
    const a = out[i - 1];
    const b = out[i];
    const c = out[i + 1];
    if ((Math.abs(a.x - b.x) < 0.01 && Math.abs(b.x - c.x) < 0.01) || (Math.abs(a.y - b.y) < 0.01 && Math.abs(b.y - c.y) < 0.01)) out.splice(i, 1);
  }
  return out;
}

/** Mitte eines Linienzugs nach der Länge. */
function midOf(points: Point[]): Point {
  const total = points.slice(1).reduce((sum, p, i) => sum + dist(points[i], p), 0);
  let rest = total / 2;
  for (let i = 1; i < points.length; i++) {
    const len = dist(points[i - 1], points[i]);
    if (rest <= len && len > 0) {
      const t = rest / len;
      return { x: points[i - 1].x + (points[i].x - points[i - 1].x) * t, y: points[i - 1].y + (points[i].y - points[i - 1].y) * t };
    }
    rest -= len;
  }
  return points[0];
}

const STUB = 24;

/** Rechtwinkliger Weg von `p1` (verlässt das Element Richtung `n1`) nach `p2` (erreicht es gegen `n2`). */
function elbowPoints(p1: Point, n1: Point, p2: Point, n2: Point): Point[] {
  const o1 = { x: p1.x + n1.x * STUB, y: p1.y + n1.y * STUB };
  const o2 = { x: p2.x + n2.x * STUB, y: p2.y + n2.y * STUB };
  const h1 = n1.x !== 0;
  const h2 = n2.x !== 0;

  if (h1 && h2) {
    const facing = n1.x * (p2.x - p1.x) > 0 && n2.x * (p1.x - p2.x) > 0;
    if (facing) {
      const mx = (p1.x + p2.x) / 2;
      return [p1, { x: mx, y: p1.y }, { x: mx, y: p2.y }, p2];
    }
    if (n1.x === n2.x) {
      const x = n1.x > 0 ? Math.max(o1.x, o2.x) : Math.min(o1.x, o2.x);
      return [p1, { x, y: p1.y }, { x, y: p2.y }, p2];
    }
    const my = (p1.y + p2.y) / 2;
    return [p1, o1, { x: o1.x, y: my }, { x: o2.x, y: my }, o2, p2];
  }
  if (!h1 && !h2) {
    const facing = n1.y * (p2.y - p1.y) > 0 && n2.y * (p1.y - p2.y) > 0;
    if (facing) {
      const my = (p1.y + p2.y) / 2;
      return [p1, { x: p1.x, y: my }, { x: p2.x, y: my }, p2];
    }
    if (n1.y === n2.y) {
      const y = n1.y > 0 ? Math.max(o1.y, o2.y) : Math.min(o1.y, o2.y);
      return [p1, { x: p1.x, y }, { x: p2.x, y }, p2];
    }
    const mx = (p1.x + p2.x) / 2;
    return [p1, o1, { x: mx, y: o1.y }, { x: mx, y: o2.y }, o2, p2];
  }
  // Eine Seite waagerecht, die andere senkrecht: eine Ecke genügt, wenn die Richtungen passen
  const corner = h1 ? { x: p2.x, y: p1.y } : { x: p1.x, y: p2.y };
  const okOut = h1 ? n1.x * (corner.x - p1.x) > 0 : n1.y * (corner.y - p1.y) > 0;
  const okIn = h2 ? n2.x * (corner.x - p2.x) > 0 : n2.y * (corner.y - p2.y) > 0;
  if (okOut && okIn) return [p1, corner, p2];
  return [p1, o1, h1 ? { x: o1.x, y: o2.y } : { x: o2.x, y: o1.y }, o2, p2];
}

/** Pfad und Endpunkte einer Verbindung zwischen zwei Elementen. */
export function edgeGeometry(a: DNode, b: DNode, edge: Pick<DEdge, "line" | "fromSide" | "toSide">): EdgeGeometry {
  const auto = autoSides(a, b);
  const fixedFrom = edge.fromSide !== "";
  const fixedTo = edge.toSide !== "";
  // Ist nur eine Seite vorgegeben, sucht sich die andere die Seite, die ihr am nächsten liegt
  const sa: Side = edge.fromSide || (edge.toSide !== "" ? nearestSide(a, anchorOf(b, edge.toSide)) : auto[0]);
  const sb: Side = edge.toSide || (edge.fromSide !== "" ? nearestSide(b, anchorOf(a, edge.fromSide)) : auto[1]);

  if (edge.line === "straight") {
    // Ohne feste Seite geht die Linie von Mitte zu Mitte und endet am Rand
    const p1 = fixedFrom ? anchorOf(a, sa) : boundaryToward(a, centerOf(b));
    const p2 = fixedTo ? anchorOf(b, sb) : boundaryToward(b, centerOf(a));
    const dir = unit({ x: p2.x - p1.x, y: p2.y - p1.y });
    return { d: `M${p1.x},${p1.y} L${p2.x},${p2.y}`, start: p1, end: p2, startDir: { x: -dir.x, y: -dir.y }, endDir: dir, mid: { x: (p1.x + p2.x) / 2, y: (p1.y + p2.y) / 2 } };
  }

  const p1 = anchorOf(a, sa);
  const p2 = anchorOf(b, sb);
  const n1 = NORMAL[sa];
  const n2 = NORMAL[sb];

  if (edge.line === "elbow") {
    const pts = simplify(elbowPoints(p1, n1, p2, n2));
    return { d: roundedPath(pts, 10), start: p1, end: p2, startDir: n1, endDir: { x: -n2.x, y: -n2.y }, mid: midOf(pts) };
  }

  const k = Math.min(200, Math.max(36, dist(p1, p2) * 0.4));
  const c1 = { x: p1.x + n1.x * k, y: p1.y + n1.y * k };
  const c2 = { x: p2.x + n2.x * k, y: p2.y + n2.y * k };
  const mid = {
    x: 0.125 * p1.x + 0.375 * c1.x + 0.375 * c2.x + 0.125 * p2.x,
    y: 0.125 * p1.y + 0.375 * c1.y + 0.375 * c2.y + 0.125 * p2.y,
  };
  return { d: `M${p1.x},${p1.y} C${c1.x},${c1.y} ${c2.x},${c2.y} ${p2.x},${p2.y}`, start: p1, end: p2, startDir: n1, endDir: { x: -n2.x, y: -n2.y }, mid };
}

/** Dreieck der Pfeilspitze an `tip`, `dir` zeigt in Richtung der Spitze. */
export function arrowHead(tip: Point, dir: Point, size = 10): string {
  const back = { x: tip.x - dir.x * size, y: tip.y - dir.y * size };
  const side = { x: -dir.y * size * 0.45, y: dir.x * size * 0.45 };
  return `M${tip.x},${tip.y} L${back.x + side.x},${back.y + side.y} L${back.x - side.x},${back.y - side.y} Z`;
}

/** Welche Pfeilspitzen eine Verbindung hat: am Ende, am Anfang oder beides. */
export const hasArrowAt = (arrow: ArrowKind, where: "start" | "end") => arrow === "both" || arrow === where;

/** Die Seite, an der ein Punkt dem Element am nächsten liegt. */
export function nearestSide(n: Rect, p: Point): Side {
  let best: Side = "top";
  let bestDist = Infinity;
  for (const s of SIDES) {
    const d = dist(anchorOf(n, s), p);
    if (d < bestDist) {
      bestDist = d;
      best = s;
    }
  }
  return best;
}

export { NORMAL };
