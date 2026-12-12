import { forwardRef, useCallback, useEffect, useImperativeHandle, useLayoutEffect, useMemo, useRef, useState, type PointerEvent as ReactPointerEvent } from "react";
import { Maximize, ZoomIn, ZoomOut } from "lucide-react";
import { anchorOf, arrowHead, edgeGeometry, hasArrowAt, type EdgeGeometry } from "../../lib/diagramGeometry";
import { boundsOf, clamp, GRID, intersects, makeNode, MIN_H, MIN_W, snap, type DEdge, type DNode, type Point, type Rect, type Side } from "../../lib/diagrams";
import { guidesFor, snapEdge, snapToOthers, type Guide } from "../../lib/diagramGuides";
import { addNode, carriedByFrames, connectNodes, moveNodes, patchEdges, patchNodes } from "../../lib/diagramOps";
import type { ResolvedLink } from "../../lib/diagramLinks";
import { NodeView } from "./DiagramNode";
import type { DiagramCommands } from "./useDiagramCommands";
import type { DiagramEditor } from "./useDiagramEditor";

const ZOOM_MIN = 0.15;
const ZOOM_MAX = 3;
/** So weit muss der Zeiger wandern, bevor aus einem Klick ein Ziehen wird (Bildschirm-Pixel). */
const DRAG_THRESHOLD = 4;
/** Wie nah (in Bildschirm-Pixeln) ein Element an eine Hilfslinie heran muss, damit es einrastet. */
const SNAP_PX = 7;

export type Editing = { kind: "node" | "edge"; id: string } | null;

export interface CanvasHandle {
  fit: () => void;
  /** Mitte der sichtbaren Fläche in Koordinaten des Diagramms */
  center: () => Point;
  focus: () => void;
}

export interface MenuRequest {
  x: number;
  y: number;
  world: Point;
  target: { kind: "node" | "edge" | "canvas"; id?: string };
}

interface CanvasProps {
  editor: DiagramEditor;
  commands: DiagramCommands;
  selection: ReadonlySet<string>;
  setSelection: (next: Set<string>) => void;
  snapOn: boolean;
  /** „pan“: Ziehen verschiebt die Ansicht statt zu markieren */
  tool: "select" | "pan";
  editing: Editing;
  setEditing: (e: Editing) => void;
  onMenu: (request: MenuRequest) => void;
  /** Name und Zustand des Ziels eines Verweises */
  linkInfo: (node: DNode) => ResolvedLink | null;
  onOpenLink: (node: DNode) => void;
}

type HandleId = "nw" | "n" | "ne" | "e" | "se" | "s" | "sw" | "w";
const HANDLES: HandleId[] = ["nw", "n", "ne", "e", "se", "s", "sw", "w"];

/** Verfolgt einen Zeiger über das ganze Fenster hinweg, bis er losgelassen wird; Esc bricht ab. */
function track(onMove: (e: PointerEvent) => void, onEnd: (e: PointerEvent | null, cancelled: boolean) => void) {
  const stop = () => {
    window.removeEventListener("pointermove", move);
    window.removeEventListener("pointerup", up);
    window.removeEventListener("keydown", key, true);
  };
  const move = (e: PointerEvent) => onMove(e);
  const up = (e: PointerEvent) => {
    stop();
    onEnd(e, false);
  };
  const key = (e: KeyboardEvent) => {
    if (e.key !== "Escape") return;
    e.stopPropagation();
    stop();
    onEnd(null, true);
  };
  window.addEventListener("pointermove", move);
  window.addEventListener("pointerup", up);
  window.addEventListener("keydown", key, true);
}

const strokeOf = (e: DEdge) => (e.color ? `var(--bucket-${e.color})` : e.polarity === "negative" ? "var(--negative)" : "rgba(var(--wash), 0.42)");

const labelOf = (e: DEdge) => (e.label ? `${e.polarity === "negative" ? "− " : e.polarity === "positive" ? "+ " : ""}${e.label}` : e.polarity === "negative" ? "−" : e.polarity === "positive" ? "+" : "");

export const DiagramCanvas = forwardRef<CanvasHandle, CanvasProps>(function DiagramCanvas(
  { editor, commands, selection, setSelection, snapOn, tool, editing, setEditing, onMenu, linkInfo, onOpenLink },
  ref,
) {
  const { doc, docRef } = editor;
  const wrapRef = useRef<HTMLDivElement>(null);
  const [view, setView] = useState({ x: 0, y: 0, zoom: 1 });
  const viewRef = useRef(view);
  viewRef.current = view;
  const spaceRef = useRef(false);
  const [space, setSpace] = useState(false);
  const [marquee, setMarquee] = useState<Rect | null>(null);
  /** Hilfslinien, solange ein Element gezogen wird */
  const [guides, setGuides] = useState<Guide[]>([]);
  const [connect, setConnect] = useState<{ from: string; side: Side; pointer: Point; target: string | null } | null>(null);

  const nodeMap = useMemo(() => new Map(doc.nodes.map((n) => [n.id, n])), [doc.nodes]);
  const panning = space || tool === "pan";

  const toWorld = useCallback((cx: number, cy: number): Point => {
    const r = wrapRef.current!.getBoundingClientRect();
    const v = viewRef.current;
    return { x: (cx - r.left - v.x) / v.zoom, y: (cy - r.top - v.y) / v.zoom };
  }, []);

  // --- Ansicht ---------------------------------------------------------------

  const fit = useCallback(() => {
    const el = wrapRef.current;
    if (!el) return;
    const r = el.getBoundingClientRect();
    const box = boundsOf(docRef.current.nodes);
    if (!box) return setView({ x: r.width / 2, y: r.height / 2, zoom: 1 });
    const pad = 72;
    const zoom = clamp(Math.min((r.width - pad * 2) / box.w, (r.height - pad * 2) / box.h, 1.25), ZOOM_MIN, ZOOM_MAX);
    setView({ zoom, x: r.width / 2 - (box.x + box.w / 2) * zoom, y: r.height / 2 - (box.y + box.h / 2) * zoom });
  }, [docRef]);

  const center = useCallback((): Point => {
    const r = wrapRef.current?.getBoundingClientRect();
    return r ? toWorld(r.left + r.width / 2, r.top + r.height / 2) : { x: 0, y: 0 };
  }, [toWorld]);

  useImperativeHandle(ref, () => ({ fit, center, focus: () => wrapRef.current?.focus() }), [fit, center]);

  // Beim Öffnen alles zeigen, und wieder, wenn ein Inhalt in die leere Fläche kommt
  useLayoutEffect(() => fit(), [fit, editor.fitToken]);

  const zoomAt = useCallback((clientX: number, clientY: number, factor: number) => {
    const r = wrapRef.current!.getBoundingClientRect();
    setView((v) => {
      const zoom = clamp(v.zoom * factor, ZOOM_MIN, ZOOM_MAX);
      const px = clientX - r.left;
      const py = clientY - r.top;
      return { zoom, x: px - (px - v.x) * (zoom / v.zoom), y: py - (py - v.y) * (zoom / v.zoom) };
    });
  }, []);

  const zoomCenter = (factor: number) => {
    const r = wrapRef.current!.getBoundingClientRect();
    zoomAt(r.left + r.width / 2, r.top + r.height / 2, factor);
  };

  // Mausrad verschiebt, Strg + Mausrad (und Zwei-Finger-Zoom am Touchpad) zoomt am Zeiger
  useEffect(() => {
    const el = wrapRef.current;
    if (!el) return;
    const onWheel = (e: WheelEvent) => {
      e.preventDefault();
      if (e.ctrlKey || e.metaKey) zoomAt(e.clientX, e.clientY, Math.exp(-e.deltaY * 0.0015));
      else setView((v) => ({ ...v, x: v.x - (e.shiftKey ? e.deltaY : e.deltaX), y: v.y - (e.shiftKey ? 0 : e.deltaY) }));
    };
    el.addEventListener("wheel", onWheel, { passive: false });
    return () => el.removeEventListener("wheel", onWheel);
  }, [zoomAt]);

  // --- Gesten ----------------------------------------------------------------

  const startPan = (e: ReactPointerEvent) => {
    e.preventDefault();
    const start = { x: e.clientX, y: e.clientY };
    const origin = viewRef.current;
    track(
      (ev) => setView({ ...origin, x: origin.x + ev.clientX - start.x, y: origin.y + ev.clientY - start.y }),
      () => undefined,
    );
  };

  const startMarquee = (e: ReactPointerEvent) => {
    const start = toWorld(e.clientX, e.clientY);
    const origin = { x: e.clientX, y: e.clientY };
    const additive = e.shiftKey || e.ctrlKey || e.metaKey;
    const base = additive ? new Set(selection) : new Set<string>();
    let moved = false;
    track(
      (ev) => {
        if (!moved && Math.hypot(ev.clientX - origin.x, ev.clientY - origin.y) < DRAG_THRESHOLD) return;
        moved = true;
        const p = toWorld(ev.clientX, ev.clientY);
        const rect = { x: Math.min(start.x, p.x), y: Math.min(start.y, p.y), w: Math.abs(p.x - start.x), h: Math.abs(p.y - start.y) };
        setMarquee(rect);
        const hits = docRef.current.nodes
          // Ein Rahmen wird nur gewählt, wenn die Markierung ihn ganz umschließt; sonst käme man in einem Rahmen nie zum Markieren
          .filter((n) => (n.shape === "frame" ? rect.x <= n.x && rect.y <= n.y && rect.x + rect.w >= n.x + n.w && rect.y + rect.h >= n.y + n.h : intersects(rect, n)))
          .map((n) => n.id);
        setSelection(new Set([...base, ...hits]));
      },
      () => {
        setMarquee(null);
        if (!moved && !additive) setSelection(new Set());
      },
    );
  };

  const onBackgroundDown = (e: ReactPointerEvent<HTMLDivElement>) => {
    if (e.button === 1 || (e.button === 0 && panning)) return startPan(e);
    if (e.button !== 0) return;
    wrapRef.current?.focus();
    setEditing(null);
    startMarquee(e);
  };

  const startMove = (e: ReactPointerEvent, node: DNode, sel: ReadonlySet<string>, toggleOffOnClick: boolean) => {
    const base = docRef.current;
    const ids = new Set(base.nodes.filter((n) => sel.has(n.id)).map((n) => n.id));
    ids.add(node.id);
    // Ein Rahmen nimmt alles mit, was in ihm liegt (mit Alt bleibt es stehen)
    if (!e.altKey) for (const id of carriedByFrames(base, ids)) ids.add(id);
    const origin = base.nodes.find((n) => n.id === node.id)!;
    const box0 = boundsOf(base.nodes.filter((n) => ids.has(n.id)))!;
    // Woran sich das Gezogene ausrichtet: alle anderen Elemente außer Rahmen
    const others = base.nodes.filter((n) => !ids.has(n.id) && n.shape !== "frame");
    const start = { x: e.clientX, y: e.clientY };
    const sc = viewRef.current.zoom;
    let moved = false;
    track(
      (ev) => {
        if (!moved) {
          if (Math.hypot(ev.clientX - start.x, ev.clientY - start.y) < DRAG_THRESHOLD) return;
          moved = true;
          editor.begin();
        }
        const dx = (ev.clientX - start.x) / sc;
        const dy = (ev.clientY - start.y) / sc;
        // Ohne Einrasten am Raster ausgerichtet wird am angefassten Element, die anderen behalten ihren Abstand dazu
        let fdx = snap(origin.x + dx, snapOn && !ev.altKey) - origin.x;
        let fdy = snap(origin.y + dy, snapOn && !ev.altKey) - origin.y;
        if (!ev.altKey) {
          // Hilfslinien gehen vor: liegt das Gezogene nahe an den Kanten, Mitten oder Abständen anderer, rastet es dort ein
          const hit = snapToOthers({ x: box0.x + dx, y: box0.y + dy, w: box0.w, h: box0.h }, others, SNAP_PX / sc);
          const onX = hit.dx !== 0 || hit.guides.some((g) => g.axis === "x");
          const onY = hit.dy !== 0 || hit.guides.some((g) => g.axis === "y");
          if (onX) fdx = dx + hit.dx;
          if (onY) fdy = dy + hit.dy;
        }
        editor.live(moveNodes(base, ids, fdx, fdy));
        setGuides(ev.altKey ? [] : guidesFor({ x: box0.x + fdx, y: box0.y + fdy, w: box0.w, h: box0.h }, others));
      },
      (_ev, cancelled) => {
        setGuides([]);
        if (moved) {
          if (cancelled) editor.live(base);
          editor.end();
        } else if (!cancelled) {
          if (toggleOffOnClick) {
            const next = new Set(sel);
            next.delete(node.id);
            setSelection(next);
          } else if (sel.size > 1 && !e.shiftKey && !e.ctrlKey && !e.metaKey) setSelection(new Set([node.id]));
        }
      },
    );
  };

  const onNodeDown = (e: ReactPointerEvent<HTMLDivElement>, node: DNode) => {
    if (e.button === 1 || (e.button === 0 && panning)) return;
    if (e.button === 2) {
      if (!selection.has(node.id)) setSelection(new Set([node.id]));
      return;
    }
    if (e.button !== 0) return;
    e.stopPropagation();
    wrapRef.current?.focus();
    if (editing) setEditing(null);
    const additive = e.shiftKey || e.ctrlKey || e.metaKey;
    let sel: ReadonlySet<string> = selection;
    let toggleOff = false;
    if (additive) {
      if (selection.has(node.id)) toggleOff = true;
      else {
        sel = new Set([...selection, node.id]);
        setSelection(new Set(sel));
      }
    } else if (!selection.has(node.id)) {
      sel = new Set([node.id]);
      setSelection(new Set(sel));
    }
    startMove(e, node, sel, toggleOff);
  };

  const startResize = (e: ReactPointerEvent, node: DNode, handle: HandleId) => {
    e.stopPropagation();
    e.preventDefault();
    const base = docRef.current;
    const start = toWorld(e.clientX, e.clientY);
    const others = base.nodes.filter((n) => n.id !== node.id && n.shape !== "frame");
    const reach = SNAP_PX / viewRef.current.zoom;
    editor.begin();
    track(
      (ev) => {
        const p = toWorld(ev.clientX, ev.clientY);
        let x1 = node.x;
        let y1 = node.y;
        let x2 = node.x + node.w;
        let y2 = node.y + node.h;
        const on = snapOn && !ev.altKey;
        // Eine Kante rastet an den Linien anderer Elemente ein, sonst am Raster
        const edge = (value: number, axis: "x" | "y") => (ev.altKey ? value : (snapEdge(value, others, axis, reach) ?? snap(value, on)));
        if (handle.includes("w")) x1 = edge(node.x + p.x - start.x, "x");
        if (handle.includes("e")) x2 = edge(node.x + node.w + p.x - start.x, "x");
        if (handle.includes("n")) y1 = edge(node.y + p.y - start.y, "y");
        if (handle.includes("s")) y2 = edge(node.y + node.h + p.y - start.y, "y");
        if (x2 - x1 < MIN_W) {
          if (handle.includes("w")) x1 = x2 - MIN_W;
          else x2 = x1 + MIN_W;
        }
        if (y2 - y1 < MIN_H) {
          if (handle.includes("n")) y1 = y2 - MIN_H;
          else y2 = y1 + MIN_H;
        }
        editor.live(patchNodes(base, [node.id], { x: x1, y: y1, w: x2 - x1, h: y2 - y1 }));
        setGuides(ev.altKey ? [] : guidesFor({ x: x1, y: y1, w: x2 - x1, h: y2 - y1 }, others, { gaps: false }));
      },
      (_ev, cancelled) => {
        setGuides([]);
        if (cancelled) editor.live(base);
        editor.end();
      },
    );
  };

  const startConnect = (e: ReactPointerEvent<HTMLElement>, node: DNode, side: Side) => {
    if (e.button !== 0) return;
    setEditing(null);
    const origin = { x: e.clientX, y: e.clientY };
    const targetAt = (cx: number, cy: number) => {
      const el = document.elementFromPoint(cx, cy)?.closest<HTMLElement>("[data-node-id]");
      const id = el?.dataset.nodeId ?? null;
      const target = id ? docRef.current.nodes.find((n) => n.id === id) : undefined;
      return target && target.id !== node.id && target.shape !== "frame" ? target.id : null;
    };
    setConnect({ from: node.id, side, pointer: anchorOf(node, side), target: null });
    track(
      (ev) => setConnect({ from: node.id, side, pointer: toWorld(ev.clientX, ev.clientY), target: targetAt(ev.clientX, ev.clientY) }),
      (ev, cancelled) => {
        setConnect(null);
        if (cancelled || !ev) return;
        if (Math.hypot(ev.clientX - origin.x, ev.clientY - origin.y) < DRAG_THRESHOLD * 3) return;
        const current = docRef.current;
        const p = toWorld(ev.clientX, ev.clientY);
        const targetId = targetAt(ev.clientX, ev.clientY);

        if (targetId) {
          const dot = document.elementFromPoint(ev.clientX, ev.clientY)?.closest<HTMLElement>("[data-side]")?.dataset.side as Side | undefined;
          // Auf einem Anschlusspunkt abgelegt gilt dessen Seite; sonst sucht sich die Linie die zugewandte Seite selbst
          const made = connectNodes(current, node.id, targetId, { fromSide: side, toSide: dot ?? "" });
          if (made) {
            editor.commit(made.doc);
            setSelection(new Set([made.edge.id]));
          } else {
            // Die Verbindung gibt es schon: auf sie zeigen
            const existing = current.edges.find((x) => x.from === node.id && x.to === targetId);
            if (existing) setSelection(new Set([existing.id]));
          }
          return;
        }

        // Losgelassen auf freier Fläche: dort ein neues Element anlegen und verbinden
        const created = makeNode("card", { x: snap(p.x, snapOn), y: snap(p.y, snapOn) });
        const made = connectNodes(addNode(current, created), node.id, created.id, { fromSide: side });
        if (!made) return;
        editor.commit(made.doc);
        setSelection(new Set([created.id]));
        setEditing({ kind: "node", id: created.id });
      },
    );
  };

  const onEdgeDown = (e: ReactPointerEvent, edge: DEdge) => {
    if (e.button === 1 || (e.button === 0 && panning)) return;
    if (e.button !== 0 && e.button !== 2) return;
    e.stopPropagation();
    wrapRef.current?.focus();
    setEditing(null);
    if (e.shiftKey || e.ctrlKey || e.metaKey) {
      const next = new Set(selection);
      if (next.has(edge.id)) next.delete(edge.id);
      else next.add(edge.id);
      setSelection(next);
    } else if (!selection.has(edge.id) || selection.size > 1) setSelection(new Set([edge.id]));
  };

  // --- Tastatur und Menüs -------------------------------------------------------

  const onKeyDown = (e: React.KeyboardEvent) => {
    if (editing || (e.target as HTMLElement).closest("input, textarea, select, [contenteditable]")) return;
    const mod = e.ctrlKey || e.metaKey;
    const key = e.key.toLowerCase();
    const step = (snapOn ? GRID : 1) * (e.shiftKey ? 5 : 1);

    if (key === " ") {
      e.preventDefault();
      spaceRef.current = true;
      setSpace(true);
    } else if (mod && key === "z") {
      e.preventDefault();
      if (e.shiftKey) editor.redo();
      else editor.undo();
    } else if (mod && key === "y") {
      e.preventDefault();
      editor.redo();
    } else if (mod && key === "a") {
      e.preventDefault();
      commands.selectAll();
    } else if (mod && key === "c") {
      e.preventDefault();
      commands.copy();
    } else if (mod && key === "x") {
      e.preventDefault();
      commands.cut();
    } else if (mod && key === "v") {
      e.preventDefault();
      commands.paste();
    } else if (mod && key === "d") {
      e.preventDefault();
      commands.duplicate();
    } else if (key === "delete" || key === "backspace") {
      e.preventDefault();
      commands.remove();
    } else if (key === "escape") {
      setSelection(new Set());
    } else if ((key === "enter" || key === "f2") && selection.size === 1) {
      const id = [...selection][0];
      if (nodeMap.has(id)) setEditing({ kind: "node", id });
      else if (docRef.current.edges.some((x) => x.id === id)) setEditing({ kind: "edge", id });
    } else if (key === "arrowleft") {
      e.preventDefault();
      commands.nudge(-step, 0);
    } else if (key === "arrowright") {
      e.preventDefault();
      commands.nudge(step, 0);
    } else if (key === "arrowup") {
      e.preventDefault();
      commands.nudge(0, -step);
    } else if (key === "arrowdown") {
      e.preventDefault();
      commands.nudge(0, step);
    } else if (key === "f" && !mod) {
      fit();
    }
  };

  const onKeyUp = (e: React.KeyboardEvent) => {
    if (e.key === " ") {
      spaceRef.current = false;
      setSpace(false);
    }
  };

  const onContextMenu = (e: React.MouseEvent) => {
    e.preventDefault();
    const el = e.target as Element;
    const nodeId = el.closest<HTMLElement>("[data-node-id]")?.dataset.nodeId;
    const edgeId = el.closest<HTMLElement>("[data-edge-id]")?.dataset.edgeId;
    onMenu({
      x: e.clientX,
      y: e.clientY,
      world: toWorld(e.clientX, e.clientY),
      target: nodeId ? { kind: "node", id: nodeId } : edgeId ? { kind: "edge", id: edgeId } : { kind: "canvas" },
    });
  };

  const onDoubleClick = (e: React.MouseEvent) => {
    if ((e.target as Element).closest("[data-node-id], [data-edge-id], .dg-zoom")) return;
    const p = toWorld(e.clientX, e.clientY);
    commands.add("card", p);
  };

  // --- Zeichnen ------------------------------------------------------------------

  const edges = useMemo(
    () =>
      doc.edges.flatMap((e) => {
        const a = nodeMap.get(e.from);
        const b = nodeMap.get(e.to);
        return a && b ? [{ edge: e, geo: edgeGeometry(a, b, e) }] : [];
      }),
    [doc.edges, nodeMap],
  );

  // Rahmen liegen unter allem anderen, egal wo sie in der Liste stehen
  const frames = useMemo(() => doc.nodes.filter((n) => n.shape === "frame"), [doc.nodes]);
  const others = useMemo(() => doc.nodes.filter((n) => n.shape !== "frame"), [doc.nodes]);

  const single = selection.size === 1 ? [...selection][0] : null;
  const resizable = single !== null ? nodeMap.get(single) : undefined;

  const onEditDone = useCallback(
    (node: DNode, title: string | null) => {
      setEditing(null);
      wrapRef.current?.focus();
      if (title !== null && title !== node.title) editor.commit(patchNodes(docRef.current, [node.id], { title }));
    },
    [editor, docRef, setEditing],
  );

  const onNodeDouble = useCallback((node: DNode) => setEditing({ kind: "node", id: node.id }), [setEditing]);
  const onNodeMenu = useCallback((e: React.MouseEvent, node: DNode) => void (e.stopPropagation(), e.preventDefault(), onMenu({ x: e.clientX, y: e.clientY, world: toWorld(e.clientX, e.clientY), target: { kind: "node", id: node.id } })), [onMenu, toWorld]);

  const renderNode = (n: DNode) => {
    const info = n.link ? linkInfo(n) : null;
    return (
    <NodeView
      key={n.id}
      node={n}
      selected={selection.has(n.id)}
      editing={editing?.kind === "node" && editing.id === n.id}
      dropTarget={connect?.target === n.id}
      onPointerDown={onNodeDown}
      onDoubleClick={onNodeDouble}
      onContextMenu={onNodeMenu}
      onConnectStart={startConnect}
      onEditDone={onEditDone}
      linkTitle={info?.title ?? null}
      linkBroken={info?.broken ?? false}
      onOpenLink={onOpenLink}
    />
    );
  };

  const previewFrom = connect ? nodeMap.get(connect.from) : undefined;
  const cursor = panning ? "grab" : "default";

  return (
    <div
      ref={wrapRef}
      className={`dg-canvas${panning ? " panning" : ""}`}
      tabIndex={0}
      style={{
        backgroundSize: `${GRID * 3 * view.zoom}px ${GRID * 3 * view.zoom}px`,
        backgroundPosition: `${view.x}px ${view.y}px`,
        cursor,
      }}
      onPointerDown={onBackgroundDown}
      onKeyDown={onKeyDown}
      onKeyUp={onKeyUp}
      onBlur={() => {
        spaceRef.current = false;
        setSpace(false);
      }}
      onContextMenu={onContextMenu}
      onDoubleClick={onDoubleClick}
      aria-label="Zeichenfläche"
    >
      <div className="dg-world" style={{ transform: `translate(${view.x}px, ${view.y}px) scale(${view.zoom})`, ["--inv" as string]: 1 / view.zoom }}>
        <div className="dg-layer">{frames.map(renderNode)}</div>

        <svg className="dg-edges" width="1" height="1" aria-hidden>
          {edges.map(({ edge, geo }) => (
            <EdgePath key={edge.id} edge={edge} geo={geo} selected={selection.has(edge.id)} onPointerDown={onEdgeDown} onDoubleClick={() => setEditing({ kind: "edge", id: edge.id })} />
          ))}
          {previewFrom && connect && (
            <path
              className="dg-preview"
              d={`M${anchorOf(previewFrom, connect.side).x},${anchorOf(previewFrom, connect.side).y} L${connect.pointer.x},${connect.pointer.y}`}
              fill="none"
            />
          )}
        </svg>

        <div className="dg-layer">{others.map(renderNode)}</div>

        {/* Beschriftungen liegen über den Elementen, damit sie sich immer anklicken lassen */}
        <div className="dg-layer">
          {edges.map(({ edge, geo }) => (
            <EdgeLabel
              key={edge.id}
              edge={edge}
              geo={geo}
              selected={selection.has(edge.id)}
              editing={editing?.kind === "edge" && editing.id === edge.id}
              onPointerDown={onEdgeDown}
              onDoubleClick={() => setEditing({ kind: "edge", id: edge.id })}
              onDone={(label) => {
                setEditing(null);
                wrapRef.current?.focus();
                if (label !== null && label.trim() !== edge.label) editor.commit(patchEdges(docRef.current, [edge.id], { label: label.trim() }));
              }}
            />
          ))}
        </div>

        {resizable && !editing && (
          <div className="dg-selection" style={{ left: resizable.x, top: resizable.y, width: resizable.w, height: resizable.h }}>
            {HANDLES.map((h) => (
              <span key={h} className={`dg-handle dg-handle-${h}`} onPointerDown={(e) => startResize(e, resizable, h)} />
            ))}
          </div>
        )}

        {guides.length > 0 && <GuideLines guides={guides} zoom={view.zoom} />}

        {marquee && <div className="dg-marquee" style={{ left: marquee.x, top: marquee.y, width: marquee.w, height: marquee.h }} />}
      </div>

      {doc.nodes.length === 0 && (
        <div className="dg-hint">
          <p>Eine leere Fläche.</p>
          <p className="muted">Doppelklick legt ein Element an. Oder wähle oben „Hinzufügen“ und zieh dann von einem Punkt am Rand zum nächsten Element, um sie zu verbinden.</p>
        </div>
      )}

      <div className="dg-zoom" onPointerDown={(e) => e.stopPropagation()} onDoubleClick={(e) => e.stopPropagation()}>
        <button type="button" className="icon-btn" aria-label="Verkleinern" onClick={() => zoomCenter(1 / 1.2)}>
          <ZoomOut size={15} />
        </button>
        <span title="Strg + Mausrad zoomt, das Mausrad verschiebt">{Math.round(view.zoom * 100)} %</span>
        <button type="button" className="icon-btn" aria-label="Vergrößern" onClick={() => zoomCenter(1.2)}>
          <ZoomIn size={15} />
        </button>
        <span className="dg-zoom-sep" />
        <button type="button" className="icon-btn" aria-label="Alles anzeigen" title="Alles anzeigen (F)" onClick={fit}>
          <Maximize size={15} />
        </button>
      </div>
    </div>
  );
});

function EdgePath({ edge, geo, selected, onPointerDown, onDoubleClick }: { edge: DEdge; geo: EdgeGeometry; selected: boolean; onPointerDown: (e: ReactPointerEvent, edge: DEdge) => void; onDoubleClick: () => void }) {
  const stroke = selected ? "var(--ink)" : strokeOf(edge);
  return (
    <g data-edge-id={edge.id} className={`dg-edge${selected ? " selected" : ""}`}>
      {/* Breite, unsichtbare Linie: so lässt sich die dünne Verbindung gut treffen */}
      <path d={geo.d} className="dg-edge-hit" fill="none" onPointerDown={(e) => onPointerDown(e, edge)} onDoubleClick={onDoubleClick} />
      <path d={geo.d} className="dg-edge-line" fill="none" style={{ stroke }} strokeDasharray={edge.dash ? "7 6" : undefined} />
      {hasArrowAt(edge.arrow, "end") && <path d={arrowHead(geo.end, geo.endDir)} className="dg-arrow" style={{ fill: stroke }} />}
      {hasArrowAt(edge.arrow, "start") && <path d={arrowHead(geo.start, geo.startDir)} className="dg-arrow" style={{ fill: stroke }} />}
    </g>
  );
}

function EdgeLabel({
  edge,
  geo,
  selected,
  editing,
  onPointerDown,
  onDoubleClick,
  onDone,
}: {
  edge: DEdge;
  geo: EdgeGeometry;
  selected: boolean;
  editing: boolean;
  onPointerDown: (e: ReactPointerEvent, edge: DEdge) => void;
  onDoubleClick: () => void;
  onDone: (label: string | null) => void;
}) {
  const text = labelOf(edge);
  const done = useRef(false);
  useEffect(() => {
    done.current = false;
  }, [editing]);
  if (!text && !editing) return null;

  if (editing) {
    return (
      <input
        className="dg-edge-input"
        style={{ left: geo.mid.x, top: geo.mid.y }}
        defaultValue={edge.label}
        maxLength={80}
        autoFocus
        aria-label="Beschriftung"
        placeholder="Beschriftung"
        onFocus={(e) => e.currentTarget.select()}
        onPointerDown={(e) => e.stopPropagation()}
        onDoubleClick={(e) => e.stopPropagation()}
        onBlur={(e) => {
          if (done.current) return;
          done.current = true;
          onDone(e.currentTarget.value);
        }}
        onKeyDown={(e) => {
          e.stopPropagation();
          if (e.key === "Enter" || e.key === "Escape") {
            done.current = true;
            onDone(e.key === "Enter" ? e.currentTarget.value : null);
          }
        }}
      />
    );
  }

  return (
    <button
      type="button"
      data-edge-id={edge.id}
      className={`dg-edge-label${edge.polarity === "negative" ? " negative" : ""}${selected ? " selected" : ""}`}
      style={{ left: geo.mid.x, top: geo.mid.y }}
      tabIndex={-1}
      onPointerDown={(e) => onPointerDown(e, edge)}
      onDoubleClick={(e) => {
        e.stopPropagation();
        onDoubleClick();
      }}
    >
      {text}
    </button>
  );
}

/** Die Hilfslinien beim Ziehen: gemeinsame Kanten und Mitten als dünne Linien, gleiche Abstände mit ihrer Zahl. */
function GuideLines({ guides, zoom }: { guides: Guide[]; zoom: number }) {
  const inv = 1 / zoom;
  const tick = 4 * inv;
  return (
    <svg className="dg-guides" width="1" height="1" aria-hidden>
      {guides.map((g, i) => {
        if (g.kind === "line") {
          return g.axis === "x" ? <line key={i} className="dg-guide" x1={g.pos} x2={g.pos} y1={g.from} y2={g.to} /> : <line key={i} className="dg-guide" y1={g.pos} y2={g.pos} x1={g.from} x2={g.to} />;
        }
        const label = Math.round(g.to - g.from);
        const horizontal = g.axis === "x";
        return (
          <g key={i}>
            {horizontal ? (
              <>
                <line className="dg-guide" x1={g.from} x2={g.to} y1={g.cross} y2={g.cross} />
                <line className="dg-guide" x1={g.from} x2={g.from} y1={g.cross - tick} y2={g.cross + tick} />
                <line className="dg-guide" x1={g.to} x2={g.to} y1={g.cross - tick} y2={g.cross + tick} />
              </>
            ) : (
              <>
                <line className="dg-guide" y1={g.from} y2={g.to} x1={g.cross} x2={g.cross} />
                <line className="dg-guide" y1={g.from} y2={g.from} x1={g.cross - tick} x2={g.cross + tick} />
                <line className="dg-guide" y1={g.to} y2={g.to} x1={g.cross - tick} x2={g.cross + tick} />
              </>
            )}
            <text
              className="dg-guide-label"
              x={horizontal ? (g.from + g.to) / 2 : g.cross + 8 * inv}
              y={horizontal ? g.cross - 7 * inv : (g.from + g.to) / 2}
              fontSize={11 * inv}
              textAnchor={horizontal ? "middle" : "start"}
              dominantBaseline={horizontal ? "auto" : "central"}
              style={{ strokeWidth: 3 * inv }}
            >
              {label}
            </text>
          </g>
        );
      })}
    </svg>
  );
}
