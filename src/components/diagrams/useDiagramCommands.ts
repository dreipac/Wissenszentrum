import { useMemo } from "react";
import { intersects, makeNode, snap, type DNode, type Point, type Shape } from "../../lib/diagrams";
import {
  addNode,
  alignNodes,
  bringToFront,
  carriedByFrames,
  connectNodes,
  copyItems,
  distributeNodes,
  flipEdge,
  moveNodes,
  pasteClip,
  removeItems,
  sendToBack,
  type AlignMode,
  type Clip,
} from "../../lib/diagramOps";
import { layoutTree, type LayoutDirection } from "../../lib/diagramLayout";
import type { Editing } from "./DiagramCanvas";
import type { DiagramEditor } from "./useDiagramEditor";

// Die Zwischenablage gehört der Sitzung, nicht dem Diagramm: so lässt sich auch in ein anderes Diagramm einfügen.
let clipboard: Clip | null = null;
let pasted = 0;

interface Options {
  editor: DiagramEditor;
  selection: ReadonlySet<string>;
  setSelection: (next: Set<string>) => void;
  setEditing: (e: Editing) => void;
  /** Mitte der sichtbaren Fläche, wo neue Elemente erscheinen */
  getCenter: () => Point;
  snapOn: boolean;
}

/** Die Befehle des Editors: für Tastatur, Menüs und die Seitenleiste mit den Eigenschaften. */
export function useDiagramCommands({ editor, selection, setSelection, setEditing, getCenter, snapOn }: Options) {
  const { commit, docRef } = editor;

  return useMemo(() => {
    const doc = () => docRef.current;
    const nodeIds = () => doc().nodes.filter((n) => selection.has(n.id)).map((n) => n.id);

    /** Die freie Stelle, die der Mitte am nächsten liegt, damit ein neues Element nicht auf einem vorhandenen landet. */
    const freeSpot = (node: DNode): DNode => {
      const others = doc().nodes.filter((o) => o.shape !== "frame");
      const clear = (x: number, y: number) => !others.some((o) => intersects({ x: x - 16, y: y - 16, w: node.w + 32, h: node.h + 32 }, o));
      if (clear(node.x, node.y)) return node;
      const stepX = node.w + 32;
      const stepY = node.h + 32;
      const candidates: Point[] = [];
      for (let i = -4; i <= 4; i++) for (let j = -4; j <= 4; j++) if (i !== 0 || j !== 0) candidates.push({ x: node.x + i * stepX, y: node.y + j * stepY });
      candidates.sort((a, b) => Math.hypot(a.x - node.x, a.y - node.y) - Math.hypot(b.x - node.x, b.y - node.y));
      const found = candidates.find((c) => clear(c.x, c.y));
      return found ? { ...node, x: snap(found.x, snapOn), y: snap(found.y, snapOn) } : node;
    };

    return {
      /** Neues Element in der Mitte der Ansicht (oder bei `at`) und gleich zum Beschriften geöffnet. */
      add(shape: Shape, at?: Point, over: Partial<DNode> = {}) {
        const c = at ?? getCenter();
        const made = makeNode(shape, { x: snap(c.x, snapOn), y: snap(c.y, snapOn) }, over);
        // Wo man hingezeigt hat, bleibt es; in der Mitte der Ansicht sucht es sich eine freie Stelle
        const node = at ? made : freeSpot(made);
        commit(addNode(doc(), node));
        setSelection(new Set([node.id]));
        setEditing({ kind: "node", id: node.id });
        return node;
      },

      copy() {
        if (selection.size === 0) return;
        clipboard = copyItems(doc(), selection);
        pasted = 0;
      },

      paste(at?: Point) {
        if (!clipboard || clipboard.nodes.length === 0) return;
        pasted += 1;
        let offset = { x: 24 * pasted, y: 24 * pasted };
        if (at) {
          const first = clipboard.nodes[0];
          offset = { x: snap(at.x - first.x, snapOn), y: snap(at.y - first.y, snapOn) };
        }
        const result = pasteClip(doc(), clipboard, offset);
        commit(result.doc);
        setSelection(new Set(result.ids));
      },

      cut() {
        if (selection.size === 0) return;
        clipboard = copyItems(doc(), selection);
        pasted = 0;
        commit(removeItems(doc(), selection));
        setSelection(new Set());
      },

      duplicate() {
        if (selection.size === 0) return;
        const clip = copyItems(doc(), selection);
        const result = pasteClip(doc(), clip, { x: 24, y: 24 });
        commit(result.doc);
        setSelection(new Set(result.ids));
      },

      remove() {
        if (selection.size === 0) return;
        commit(removeItems(doc(), selection));
        setSelection(new Set());
      },

      selectAll() {
        setSelection(new Set(doc().nodes.map((n) => n.id)));
      },

      nudge(dx: number, dy: number) {
        const ids = new Set(nodeIds());
        if (ids.size === 0) return;
        for (const id of carriedByFrames(doc(), ids)) ids.add(id);
        commit(moveNodes(doc(), ids, dx, dy));
      },

      align(mode: AlignMode) {
        commit(alignNodes(doc(), selection, mode));
      },

      distribute(axis: "h" | "v") {
        commit(distributeNodes(doc(), selection, axis));
      },

      /** Baum anordnen: die gewählten Elemente, ohne Auswahl alle. */
      arrange(direction: LayoutDirection) {
        commit(layoutTree(doc(), nodeIds().length > 1 ? new Set(nodeIds()) : null, direction));
      },

      bringToFront() {
        commit(bringToFront(doc(), selection));
      },

      sendToBack() {
        commit(sendToBack(doc(), selection));
      },

      flip(edgeId: string) {
        commit(flipEdge(doc(), edgeId));
      },

      /** Verbindet genau zwei gewählte Elemente in der Reihenfolge der Auswahl. */
      connectSelected() {
        const ids = nodeIds();
        if (ids.length !== 2) return;
        const order = [...selection].filter((id) => ids.includes(id));
        const result = connectNodes(doc(), order[0], order[1]) ?? connectNodes(doc(), order[1], order[0]);
        if (!result) return;
        commit(result.doc);
        setSelection(new Set([result.edge.id]));
        setEditing({ kind: "edge", id: result.edge.id });
      },

      get hasClipboard() {
        return clipboard !== null && clipboard.nodes.length > 0;
      },
    };
    // `selection` ändert sich oft; die Befehle lesen sonst immer den frischen Stand aus docRef
  }, [commit, docRef, selection, setSelection, setEditing, getCenter, snapOn]);
}

export type DiagramCommands = ReturnType<typeof useDiagramCommands>;
