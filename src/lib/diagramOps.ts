/** Änderungen an einem Diagramm als reine Funktionen: jede liefert ein neues Dokument und lässt das alte unberührt. */
import { boundsOf, makeEdge, newId, type DEdge, type DNode, type DiagramDoc, type Point } from "./diagrams";

type Ids = ReadonlySet<string> | readonly string[];

const has = (ids: Ids, id: string) => (Array.isArray(ids) ? (ids as readonly string[]).includes(id) : (ids as ReadonlySet<string>).has(id));

export function patchNodes(doc: DiagramDoc, ids: Ids, patch: Partial<DNode> | ((n: DNode) => Partial<DNode>)): DiagramDoc {
  return { ...doc, nodes: doc.nodes.map((n) => (has(ids, n.id) ? { ...n, ...(typeof patch === "function" ? patch(n) : patch) } : n)) };
}

export function patchEdges(doc: DiagramDoc, ids: Ids, patch: Partial<DEdge>): DiagramDoc {
  return { ...doc, edges: doc.edges.map((e) => (has(ids, e.id) ? { ...e, ...patch } : e)) };
}

export const moveNodes = (doc: DiagramDoc, ids: Ids, dx: number, dy: number) => patchNodes(doc, ids, (n) => ({ x: n.x + dx, y: n.y + dy }));

export const addNode = (doc: DiagramDoc, node: DNode): DiagramDoc => ({ ...doc, nodes: [...doc.nodes, node] });

/** Entfernt Elemente und Verbindungen; Verbindungen, deren Element wegfällt, gehen mit. */
export function removeItems(doc: DiagramDoc, ids: Ids): DiagramDoc {
  const nodes = doc.nodes.filter((n) => !has(ids, n.id));
  const alive = new Set(nodes.map((n) => n.id));
  return { nodes, edges: doc.edges.filter((e) => !has(ids, e.id) && alive.has(e.from) && alive.has(e.to)) };
}

/** Legt eine Verbindung an; null, wenn sie schon besteht oder ein Element mit sich selbst verbunden würde. */
export function connectNodes(doc: DiagramDoc, from: string, to: string, over: Partial<DEdge> = {}): { doc: DiagramDoc; edge: DEdge } | null {
  if (from === to) return null;
  if (!doc.nodes.some((n) => n.id === from) || !doc.nodes.some((n) => n.id === to)) return null;
  if (doc.edges.some((e) => e.from === from && e.to === to)) return null;
  const edge = makeEdge(from, to, over);
  return { doc: { ...doc, edges: [...doc.edges, edge] }, edge };
}

export const flipEdge = (doc: DiagramDoc, id: string): DiagramDoc => {
  const edge = doc.edges.find((e) => e.id === id);
  if (!edge || doc.edges.some((e) => e.from === edge.to && e.to === edge.from)) return doc;
  return { ...doc, edges: doc.edges.map((e) => (e.id === id ? { ...e, from: e.to, to: e.from, fromSide: e.toSide, toSide: e.fromSide } : e)) };
};

// --- Zwischenablage --------------------------------------------------------

export interface Clip {
  nodes: DNode[];
  edges: DEdge[];
}

/** Die gewählten Elemente samt der Verbindungen, die ganz zwischen ihnen liegen (oder gewählt sind). */
export function copyItems(doc: DiagramDoc, ids: Ids): Clip {
  const nodes = doc.nodes.filter((n) => has(ids, n.id));
  const picked = new Set(nodes.map((n) => n.id));
  return { nodes: nodes.map((n) => ({ ...n })), edges: doc.edges.filter((e) => picked.has(e.from) && picked.has(e.to)).map((e) => ({ ...e })) };
}

/** Fügt eine Kopie ein, um `offset` verschoben und mit neuen Kennungen. Liefert die Kennungen der neuen Elemente. */
export function pasteClip(doc: DiagramDoc, clip: Clip, offset: Point): { doc: DiagramDoc; ids: string[] } {
  const map = new Map(clip.nodes.map((n) => [n.id, newId("n")]));
  const nodes = clip.nodes.map((n) => ({ ...n, id: map.get(n.id)!, x: n.x + offset.x, y: n.y + offset.y }));
  const edges = clip.edges.map((e) => ({ ...e, id: newId("e"), from: map.get(e.from)!, to: map.get(e.to)! }));
  return { doc: { nodes: [...doc.nodes, ...nodes], edges: [...doc.edges, ...edges] }, ids: [...nodes.map((n) => n.id), ...edges.map((e) => e.id)] };
}

// --- Reihenfolge -----------------------------------------------------------

/** Die Reihenfolge der Elemente ist ihre Ebene: was weiter hinten in der Liste steht, liegt oben. */
export function bringToFront(doc: DiagramDoc, ids: Ids): DiagramDoc {
  return { ...doc, nodes: [...doc.nodes.filter((n) => !has(ids, n.id)), ...doc.nodes.filter((n) => has(ids, n.id))] };
}

export function sendToBack(doc: DiagramDoc, ids: Ids): DiagramDoc {
  return { ...doc, nodes: [...doc.nodes.filter((n) => has(ids, n.id)), ...doc.nodes.filter((n) => !has(ids, n.id))] };
}

// --- Ausrichten ------------------------------------------------------------

export type AlignMode = "left" | "hcenter" | "right" | "top" | "vcenter" | "bottom";

export const ALIGN_LABEL: Record<AlignMode, string> = {
  left: "Links ausrichten",
  hcenter: "Waagerecht zentrieren",
  right: "Rechts ausrichten",
  top: "Oben ausrichten",
  vcenter: "Senkrecht zentrieren",
  bottom: "Unten ausrichten",
};

export function alignNodes(doc: DiagramDoc, ids: Ids, mode: AlignMode): DiagramDoc {
  const picked = doc.nodes.filter((n) => has(ids, n.id));
  const box = boundsOf(picked);
  if (!box || picked.length < 2) return doc;
  return patchNodes(doc, ids, (n) => {
    switch (mode) {
      case "left":
        return { x: box.x };
      case "hcenter":
        return { x: Math.round(box.x + box.w / 2 - n.w / 2) };
      case "right":
        return { x: box.x + box.w - n.w };
      case "top":
        return { y: box.y };
      case "vcenter":
        return { y: Math.round(box.y + box.h / 2 - n.h / 2) };
      default:
        return { y: box.y + box.h - n.h };
    }
  });
}

/** Verteilt mindestens drei Elemente mit gleichen Abständen zwischen dem ersten und letzten. */
export function distributeNodes(doc: DiagramDoc, ids: Ids, axis: "h" | "v"): DiagramDoc {
  const picked = doc.nodes.filter((n) => has(ids, n.id));
  if (picked.length < 3) return doc;
  const pos = (n: DNode) => (axis === "h" ? n.x : n.y);
  const size = (n: DNode) => (axis === "h" ? n.w : n.h);
  const sorted = [...picked].sort((a, b) => pos(a) - pos(b));
  const first = sorted[0];
  const last = sorted[sorted.length - 1];
  const span = pos(last) + size(last) - pos(first);
  const gap = (span - sorted.reduce((sum, n) => sum + size(n), 0)) / (sorted.length - 1);
  const target = new Map<string, number>();
  let cursor = pos(first);
  for (const n of sorted) {
    target.set(n.id, Math.round(cursor));
    cursor += size(n) + gap;
  }
  return patchNodes(doc, ids, (n) => (axis === "h" ? { x: target.get(n.id)! } : { y: target.get(n.id)! }));
}

// --- Rahmen ----------------------------------------------------------------

/**
 * Elemente, die ein gewählter Rahmen mitnimmt: alles, dessen Mitte innerhalb des Rahmens liegt. So bleibt ein Rahmen
 * einfach ein großes Element und braucht keine Zuordnung, die man pflegen müsste.
 */
export function carriedByFrames(doc: DiagramDoc, ids: Ids): Set<string> {
  const carried = new Set<string>();
  for (const f of doc.nodes) {
    if (f.shape !== "frame" || !has(ids, f.id)) continue;
    for (const n of doc.nodes) {
      if (n.id === f.id || has(ids, n.id)) continue;
      const cx = n.x + n.w / 2;
      const cy = n.y + n.h / 2;
      if (cx >= f.x && cx <= f.x + f.w && cy >= f.y && cy <= f.y + f.h) carried.add(n.id);
    }
  }
  return carried;
}
