/** Automatische Anordnung: bringt Elemente anhand ihrer Verbindungen in eine Baumstruktur. */
import { boundsOf, GRID, type DNode, type DiagramDoc } from "./diagrams";

export type LayoutDirection = "down" | "right";

const GAP_ACROSS = 48;
const GAP_ALONG = 72;

/**
 * Ordnet die gewählten Elemente (ohne Auswahl: alle außer Rahmen) in Ebenen an: Wurzeln zuerst, jedes Kind unter oder
 * rechts neben seinem Elternteil. Die Gruppe bleibt an ihrer linken oberen Ecke. Zyklen werden an einer Stelle
 * aufgetrennt, Elemente ohne Verbindung stehen in der ersten Ebene.
 */
export function layoutTree(doc: DiagramDoc, ids: ReadonlySet<string> | null, direction: LayoutDirection): DiagramDoc {
  const pool = doc.nodes.filter((n) => n.shape !== "frame" && (!ids || ids.size === 0 || ids.has(n.id)));
  if (pool.length < 2) return doc;
  const inPool = new Set(pool.map((n) => n.id));
  const all = doc.edges.filter((e) => inPool.has(e.from) && inPool.has(e.to));

  const children = new Map<string, string[]>();
  for (const n of pool) children.set(n.id, []);
  for (const e of all) children.get(e.from)!.push(e.to);

  // Rückwärtskanten (Zyklen) finden und weglassen: iterative Tiefensuche mit Farben
  const color = new Map<string, 0 | 1 | 2>();
  const back = new Set<string>();
  for (const root of pool) {
    if (color.get(root.id)) continue;
    const stack: { id: string; i: number }[] = [{ id: root.id, i: 0 }];
    color.set(root.id, 1);
    while (stack.length > 0) {
      const top = stack[stack.length - 1];
      const kids = children.get(top.id)!;
      if (top.i >= kids.length) {
        color.set(top.id, 2);
        stack.pop();
        continue;
      }
      const next = kids[top.i++];
      if (color.get(next) === 1) back.add(`${top.id}>${next}`);
      else if (!color.get(next)) {
        color.set(next, 1);
        stack.push({ id: next, i: 0 });
      }
    }
  }
  const edges = all.filter((e) => !back.has(`${e.from}>${e.to}`));

  // Ebene = längster Weg von einer Wurzel
  const layer = new Map(pool.map((n) => [n.id, 0]));
  for (let pass = 0; pass < pool.length; pass++) {
    let changed = false;
    for (const e of edges) {
      const want = layer.get(e.from)! + 1;
      if (layer.get(e.to)! < want) {
        layer.set(e.to, want);
        changed = true;
      }
    }
    if (!changed) break;
  }

  const horizontal = direction === "right";
  const along = (n: DNode) => (horizontal ? n.w : n.h);
  const across = (n: DNode) => (horizontal ? n.h : n.w);
  const originAcross = (n: DNode) => (horizontal ? n.y : n.x);

  const rows: DNode[][] = [];
  for (const n of pool) (rows[layer.get(n.id)!] ??= []).push(n);

  const parents = new Map<string, string[]>();
  for (const e of edges) (parents.get(e.to) ?? parents.set(e.to, []).get(e.to)!).push(e.from);

  // Reihenfolge innerhalb einer Ebene: zunächst wie bisher angeordnet, dann nach dem Schwerpunkt der Eltern
  const order = new Map<string, number>();
  rows.forEach((row) => {
    row.sort((a, b) => originAcross(a) - originAcross(b));
    row.forEach((n, i) => order.set(n.id, i));
  });
  for (let sweep = 0; sweep < 2; sweep++) {
    for (let l = 1; l < rows.length; l++) {
      const key = (n: DNode) => {
        const ps = parents.get(n.id);
        return ps && ps.length > 0 ? ps.reduce((sum, p) => sum + order.get(p)!, 0) / ps.length : order.get(n.id)!;
      };
      rows[l].sort((a, b) => key(a) - key(b) || order.get(a.id)! - order.get(b.id)!);
      rows[l].forEach((n, i) => order.set(n.id, i));
    }
  }

  // Lage quer zur Richtung: jedes Kind möglichst mittig unter seinen Eltern, ohne dass sich Elemente berühren
  const centerAcross = new Map<string, number>();
  rows.forEach((row, l) => {
    if (!row) return;
    const desired = row.map((n) => {
      const ps = parents.get(n.id);
      if (l === 0 || !ps || ps.length === 0) return null;
      return ps.reduce((sum, p) => sum + centerAcross.get(p)!, 0) / ps.length;
    });
    // Elemente ohne Eltern bekommen den Platz neben ihrem Vorgänger
    const placed: number[] = [];
    let cursor = -Infinity;
    row.forEach((n, i) => {
      const want = desired[i];
      const minCenter = cursor + (cursor === -Infinity ? 0 : GAP_ACROSS) + across(n) / 2;
      const center = want === null ? (cursor === -Infinity ? 0 : minCenter) : Math.max(want, minCenter);
      placed.push(center);
      cursor = center + across(n) / 2;
    });
    // Die ganze Ebene so verschieben, dass sie im Mittel dort liegt, wo ihre Eltern sie haben wollen
    const wanted = desired.map((d, i) => (d === null ? null : d - placed[i])).filter((d): d is number => d !== null);
    const shift = wanted.length > 0 ? wanted.reduce((a, b) => a + b, 0) / wanted.length : 0;
    row.forEach((n, i) => centerAcross.set(n.id, placed[i] + shift));
  });

  // Ebenen entlang der Richtung stapeln
  const alongStart: number[] = [];
  let offset = 0;
  rows.forEach((row, l) => {
    alongStart[l] = offset;
    offset += Math.max(0, ...(row ?? []).map(along)) + GAP_ALONG;
  });

  // Alles an die alte linke obere Ecke der Gruppe setzen
  const oldBox = boundsOf(pool)!;
  const positions = new Map<string, { a: number; b: number }>();
  let minAcross = Infinity;
  for (const n of pool) minAcross = Math.min(minAcross, centerAcross.get(n.id)! - across(n) / 2);
  for (const n of pool) {
    positions.set(n.id, { a: alongStart[layer.get(n.id)!], b: centerAcross.get(n.id)! - across(n) / 2 - minAcross });
  }
  const snap = (v: number) => Math.round(v / GRID) * GRID;
  const startX = snap(oldBox.x);
  const startY = snap(oldBox.y);
  return {
    ...doc,
    nodes: doc.nodes.map((n) => {
      const p = positions.get(n.id);
      if (!p) return n;
      return horizontal ? { ...n, x: startX + snap(p.a), y: startY + snap(p.b) } : { ...n, x: startX + snap(p.b), y: startY + snap(p.a) };
    }),
  };
}
