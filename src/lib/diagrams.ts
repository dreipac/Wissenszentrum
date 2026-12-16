/**
 * Diagramme: freie Elemente und Verbindungen auf einer Zeichenfläche. Die Typen spiegeln das Dokument, das das
 * Backend speichert (src-tauri/src/diagrams.rs); die Regeln dort gelten auch hier.
 */

export type Shape = "card" | "rect" | "pill" | "ellipse" | "diamond" | "note" | "text" | "frame";
export type ColorId = "" | "blue" | "green" | "amber" | "red" | "purple" | "pink" | "teal" | "gray";
export type Side = "top" | "right" | "bottom" | "left";
export type LineKind = "curve" | "straight" | "elbow";
export type ArrowKind = "none" | "end" | "start" | "both";
export type Polarity = "" | "positive" | "negative";

/** Worauf ein Verweis zeigt: eine Notiz, eine Seite oder einen Ordner der Dokumentation oder eine Adresse im Netz. */
export type LinkKind = "note" | "doc" | "folder" | "url";

export interface DiagramLink {
  kind: LinkKind;
  /** Nummer von Notiz, Seite oder Ordner; bei einer Adresse null */
  id: number | null;
  /** Nur bei `url` */
  url: string;
}

export interface DNode {
  id: string;
  shape: Shape;
  /** Name eines Symbols aus `DIAGRAM_ICONS`, leer = keines */
  icon: string;
  color: ColorId;
  title: string;
  text: string;
  /** Verknüpftes Handelssymbol, leer = keines */
  symbol: string;
  /** Verweis auf etwas anderes; ältere Elemente haben keinen */
  link?: DiagramLink | null;
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface DEdge {
  id: string;
  from: string;
  to: string;
  label: string;
  polarity: Polarity;
  line: LineKind;
  dash: boolean;
  arrow: ArrowKind;
  color: ColorId;
  /** Leer = richtet sich nach der Lage der Elemente */
  fromSide: Side | "";
  toSide: Side | "";
}

export interface DiagramDoc {
  nodes: DNode[];
  edges: DEdge[];
}

export interface Diagram extends DiagramDoc {
  id: number;
  title: string;
  updatedAt: string;
  /** Nicht synchronisieren: bleibt nur auf diesem Rechner */
  localOnly: boolean;
}

export interface Point {
  x: number;
  y: number;
}

export interface Rect {
  x: number;
  y: number;
  w: number;
  h: number;
}

export const EMPTY_DOC: DiagramDoc = { nodes: [], edges: [] };

/** Raster, an dem sich Elemente beim Ziehen ausrichten. */
export const GRID = 8;
export const MIN_W = 40;
export const MIN_H = 28;

export const SHAPE_LABEL: Record<Shape, string> = {
  card: "Karte",
  rect: "Rechteck",
  pill: "Abgerundet",
  ellipse: "Ellipse",
  diamond: "Raute",
  note: "Notizzettel",
  text: "Text",
  frame: "Rahmen",
};

/** Reihenfolge im Menü „Hinzufügen“. */
export const SHAPES: Shape[] = ["card", "rect", "pill", "ellipse", "diamond", "note", "text", "frame"];

/** Größe, mit der ein neues Element dieser Form erscheint. */
export const SHAPE_SIZE: Record<Shape, { w: number; h: number }> = {
  card: { w: 210, h: 78 },
  rect: { w: 168, h: 72 },
  pill: { w: 168, h: 52 },
  ellipse: { w: 168, h: 88 },
  diamond: { w: 160, h: 104 },
  note: { w: 176, h: 128 },
  text: { w: 168, h: 36 },
  frame: { w: 440, h: 280 },
};

export const COLOR_LABEL: Record<ColorId, string> = {
  "": "Neutral",
  blue: "Blau",
  green: "Grün",
  amber: "Gelb",
  red: "Rot",
  purple: "Violett",
  pink: "Rosa",
  teal: "Türkis",
  gray: "Grau",
};

export const COLORS: ColorId[] = ["", "blue", "green", "amber", "red", "purple", "pink", "teal", "gray"];

export const LINE_LABEL: Record<LineKind, string> = { curve: "Kurve", straight: "Gerade", elbow: "Rechtwinklig" };
export const ARROW_LABEL: Record<ArrowKind, string> = { end: "Am Ende", start: "Am Anfang", both: "Beidseitig", none: "Keiner" };

/** Gängige Beschriftungen für Verbindungen (als Vorschlag, frei überschreibbar). */
export const EDGE_LABELS = ["führt zu", "stützt", "erhöht", "verknappt", "treibt", "wirkt auf", "bremst", "belastet", "berichtet an", "besteht aus"];

let counter = 0;

/** Neue Kennung für ein Element (`n`) oder eine Verbindung (`e`); erlaubt sind Buchstaben, Ziffern, `-` und `_`. */
export function newId(prefix: "n" | "e"): string {
  counter += 1;
  return `${prefix}_${Date.now().toString(36)}${counter.toString(36)}${Math.random().toString(36).slice(2, 5)}`;
}

export const snap = (v: number, on: boolean) => (on ? Math.round(v / GRID) * GRID : Math.round(v));

export const clamp = (v: number, min: number, max: number) => Math.min(max, Math.max(min, v));

/** Umschließendes Rechteck mehrerer Elemente, null ohne Elemente. */
export function boundsOf(nodes: Pick<DNode, "x" | "y" | "w" | "h">[]): Rect | null {
  if (nodes.length === 0) return null;
  const x1 = Math.min(...nodes.map((n) => n.x));
  const y1 = Math.min(...nodes.map((n) => n.y));
  const x2 = Math.max(...nodes.map((n) => n.x + n.w));
  const y2 = Math.max(...nodes.map((n) => n.y + n.h));
  return { x: x1, y: y1, w: x2 - x1, h: y2 - y1 };
}

export const intersects = (a: Rect, b: Rect) => a.x < b.x + b.w && a.x + a.w > b.x && a.y < b.y + b.h && a.y + a.h > b.y;

/** Ein neues Element dieser Form mit der Mitte bei `center`. */
export function makeNode(shape: Shape, center: Point, over: Partial<DNode> = {}): DNode {
  const size = SHAPE_SIZE[shape];
  return {
    id: newId("n"),
    shape,
    icon: "",
    color: shape === "note" ? "amber" : "",
    title: "",
    text: "",
    symbol: "",
    link: null,
    x: Math.round(center.x - size.w / 2),
    y: Math.round(center.y - size.h / 2),
    w: size.w,
    h: size.h,
    ...over,
  };
}

export function makeEdge(from: string, to: string, over: Partial<DEdge> = {}): DEdge {
  return { id: newId("e"), from, to, label: "", polarity: "", line: "curve", dash: false, arrow: "end", color: "", fromSide: "", toSide: "", ...over };
}

/** Die Zahlen für die Anzeige: „3 Elemente · 2 Verbindungen“. */
export const counts = (d: Pick<DiagramDoc, "nodes" | "edges">) =>
  `${d.nodes.length} ${d.nodes.length === 1 ? "Element" : "Elemente"} · ${d.edges.length} ${d.edges.length === 1 ? "Verbindung" : "Verbindungen"}`;

/** Titel zum Anzeigen und Suchen: leere Titel fallen auf die Art zurück. */
export const nodeLabel = (n: Pick<DNode, "title" | "shape">) => n.title.trim() || SHAPE_LABEL[n.shape];
