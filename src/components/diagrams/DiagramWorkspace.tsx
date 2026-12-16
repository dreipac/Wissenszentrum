import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  ArrowDown,
  ArrowRight,
  ChevronDown,
  Circle,
  ExternalLink,
  Link as LinkIcon,
  Copy,
  Diamond,
  Download,
  FileCode,
  Frame,
  Grid3x3,
  Hand,
  Image as ImageIcon,
  Pencil,
  Pill,
  Plus,
  Redo2,
  RectangleHorizontal,
  Square,
  StickyNote,
  Trash2,
  Type,
  Undo2,
  Workflow,
  X,
  type LucideIcon,
} from "lucide-react";
import { Button } from "../ui/Button";
import { SecondaryButton } from "../ui/SecondaryButton";
import { ContextMenu, type ContextMenuItem } from "../ui/ContextMenu";
import { StrategyRules } from "../trading/Rules";
import { saveBytes, safeFileName } from "../../lib/api/exportFile";
import { renderSvg, svgToPng } from "../../lib/diagramExport";
import { counts, SHAPES, SHAPE_LABEL, type Diagram, type DiagramLink, type DNode, type Shape } from "../../lib/diagrams";
import { bringToFront, flipEdge, patchNodes, removeItems, sendToBack } from "../../lib/diagramOps";
import { formatNoteTime } from "../../lib/notes";
import { DiagramCanvas, type CanvasHandle, type Editing, type MenuRequest } from "./DiagramCanvas";
import { LinkModal } from "./LinkModal";
import { useLinks } from "../../lib/diagramLinks";
import { LocalOnlyBadge } from "../sync/LocalOnly";
import { Inspector } from "./Inspector";
import { useDiagramCommands } from "./useDiagramCommands";
import { useDiagramEditor } from "./useDiagramEditor";

const SNAP_KEY = "diagramSnap";

const SHAPE_ICON: Record<Shape, LucideIcon> = {
  card: RectangleHorizontal,
  rect: Square,
  pill: Pill,
  ellipse: Circle,
  diamond: Diamond,
  note: StickyNote,
  text: Type,
  frame: Frame,
};

function readSnap(): boolean {
  try {
    return localStorage.getItem(SNAP_KEY) !== "0";
  } catch {
    return true;
  }
}

interface WorkspaceProps {
  diagram: Diagram;
  /** Öffnet den Dialog zum Umbenennen und Löschen */
  onEditDiagram: () => void;
}

type MenuState = { x: number; y: number; items: ContextMenuItem[] } | null;

/** Der Editor eines Diagramms: Kopfzeile mit den Werkzeugen, Zeichenfläche und die Eigenschaften der Auswahl. */
export function DiagramWorkspace({ diagram, onEditDiagram }: WorkspaceProps) {
  const editor = useDiagramEditor(diagram);
  const { doc } = editor;
  const [selection, setSelection] = useState<ReadonlySet<string>>(new Set());
  const [editing, setEditing] = useState<Editing>(null);
  const [snapOn, setSnapOn] = useState(readSnap);
  const [tool, setTool] = useState<"select" | "pan">("select");
  const [menu, setMenu] = useState<MenuState>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [inspectorClosed, setInspectorClosed] = useState(false);
  const [linkFor, setLinkFor] = useState<string | null>(null);
  const links = useLinks();
  const { resolve: resolveLink, open: openTarget } = links;
  const canvas = useRef<CanvasHandle>(null);
  const getCenter = useCallback(() => canvas.current?.center() ?? { x: 0, y: 0 }, []);

  const select = useCallback((next: Set<string>) => {
    setSelection(next);
    if (next.size > 0) setInspectorClosed(false);
  }, []);

  const commands = useDiagramCommands({ editor, selection, setSelection: select, setEditing, getCenter, snapOn });

  // Was es nicht mehr gibt (gelöscht, rückgängig gemacht), steht auch nicht mehr in der Auswahl
  const existing = useMemo(() => new Set([...doc.nodes.map((n) => n.id), ...doc.edges.map((e) => e.id)]), [doc]);
  useEffect(() => {
    setSelection((prev) => {
      const kept = [...prev].filter((id) => existing.has(id));
      return kept.length === prev.size ? prev : new Set(kept);
    });
    setEditing((e) => (e && !existing.has(e.id) ? null : e));
  }, [existing]);

  /** Öffnet das Ziel des Verweises eines Elements; ein Fehler erscheint als Meldung unten. */
  const openLink = useCallback(
    async (node: DNode) => {
      if (!node.link) return;
      const problem = await openTarget(node.link);
      if (problem) setNotice(problem);
    },
    [openTarget],
  );
  const linkInfo = useCallback((n: DNode) => (n.link ? resolveLink(n.link) : null), [resolveLink]);

  const saveLink = (link: DiagramLink | null) => {
    if (linkFor) editor.commit(patchNodes(editor.docRef.current, [linkFor], { link }));
    setLinkFor(null);
  };

  const toggleSnap = () => {
    setSnapOn((on) => {
      try {
        localStorage.setItem(SNAP_KEY, on ? "0" : "1");
      } catch {
        /* Merken ist nur Komfort */
      }
      return !on;
    });
  };

  const openMenu = (e: React.MouseEvent<HTMLElement>, items: ContextMenuItem[]) => {
    const r = e.currentTarget.getBoundingClientRect();
    setMenu({ x: r.left, y: r.bottom + 4, items });
  };

  const exportAs = async (kind: "png" | "svg") => {
    setNotice(null);
    try {
      const rendered = renderSvg(doc);
      const name = safeFileName(diagram.title, "Diagramm");
      if (kind === "svg") await saveBytes(name, "svg", "SVG-Grafik", "image/svg+xml", async () => new TextEncoder().encode(rendered.svg));
      else await saveBytes(name, "png", "PNG-Bild", "image/png", () => svgToPng(rendered));
    } catch (e) {
      setNotice(`Exportieren ist fehlgeschlagen: ${String(e)}`);
    }
  };

  const addItems: ContextMenuItem[] = SHAPES.map((s) => ({ label: SHAPE_LABEL[s], icon: SHAPE_ICON[s], onClick: () => commands.add(s) }));

  const arrangeItems: ContextMenuItem[] = [
    { label: "Als Baum, von oben nach unten", icon: ArrowDown, onClick: () => commands.arrange("down") },
    { label: "Als Baum, von links nach rechts", icon: ArrowRight, onClick: () => commands.arrange("right") },
  ];

  const exportItems: ContextMenuItem[] = [
    { label: "Als PNG-Bild", icon: ImageIcon, onClick: () => void exportAs("png") },
    { label: "Als SVG-Grafik", icon: FileCode, onClick: () => void exportAs("svg") },
  ];

  // Rechtsklick: die Befehle nennen ihre Ziele ausdrücklich, damit sie nicht von der gerade gültigen Auswahl abhängen
  const onMenu = useCallback(
    (req: MenuRequest) => {
      const current = () => editor.docRef.current;
      const items: ContextMenuItem[] = [];
      if (req.target.kind === "node" && req.target.id) {
        const id = req.target.id;
        const target = current().nodes.find((n) => n.id === id);
        if (target?.link) items.push({ label: "Verweis öffnen", icon: ExternalLink, onClick: () => void openLink(target) });
        items.push(
          { label: target?.link ? "Verweis ändern …" : "Verweis hinzufügen …", icon: LinkIcon, divider: Boolean(target?.link), onClick: () => setLinkFor(id) },
        );
        items.push(
          { label: "Umbenennen", icon: Pencil, divider: !target?.link, onClick: () => setEditing({ kind: "node", id }) },
          { label: "Duplizieren", icon: Copy, onClick: () => commands.duplicate() },
          { label: "Nach vorne", icon: ArrowRight, divider: true, onClick: () => editor.commit(bringToFront(current(), [id])) },
          { label: "Nach hinten", icon: ArrowRight, onClick: () => editor.commit(sendToBack(current(), [id])) },
          { label: "Löschen", icon: Trash2, danger: true, divider: true, onClick: () => commands.remove() },
        );
      } else if (req.target.kind === "edge" && req.target.id) {
        const id = req.target.id;
        items.push(
          { label: "Beschriften", icon: Pencil, onClick: () => setEditing({ kind: "edge", id }) },
          { label: "Richtung umkehren", icon: ArrowRight, onClick: () => editor.commit(flipEdge(current(), id)) },
          { label: "Löschen", icon: Trash2, danger: true, divider: true, onClick: () => editor.commit(removeItems(current(), [id])) },
        );
      } else {
        if (commands.hasClipboard) items.push({ label: "Einfügen", icon: Copy, onClick: () => commands.paste(req.world) });
        SHAPES.forEach((s, i) =>
          items.push({ label: `Neu: ${SHAPE_LABEL[s]}`, icon: SHAPE_ICON[s], divider: i === 0 && items.length > 0, onClick: () => commands.add(s, req.world) }),
        );
      }
      setMenu({ x: req.x, y: req.y, items });
    },
    [editor, commands, openLink],
  );

  const saveText = editor.save === "saving" ? "Speichert …" : editor.save === "error" ? "Nicht gespeichert" : `Gespeichert · ${formatNoteTime(diagram.updatedAt)}`;
  const showInspector = selection.size > 0 && !inspectorClosed;

  return (
    <>
      <header className="dg-head">
        <div className="dg-head-text">
          <div className="dg-title-row">
            <h2 className="dg-title">{diagram.title}</h2>
            {diagram.localOnly && <LocalOnlyBadge />}
            <button type="button" className="icon-btn" aria-label="Diagramm bearbeiten" title="Umbenennen oder löschen" onClick={onEditDiagram}>
              <Pencil size={14} />
            </button>
          </div>
          <p className="page-subtitle">
            {counts(doc)} · {saveText}
          </p>
        </div>

        <div className="dg-tools">
          <Button onClick={(e) => openMenu(e, addItems)}>
            <Plus size={16} />
            Hinzufügen
            <ChevronDown size={14} />
          </Button>

          <span className="dg-tools-sep" />
          <button type="button" className="icon-btn" disabled={!editor.canUndo} aria-label="Rückgängig" title="Rückgängig (Strg Z)" onClick={editor.undo}>
            <Undo2 size={16} />
          </button>
          <button type="button" className="icon-btn" disabled={!editor.canRedo} aria-label="Wiederholen" title="Wiederholen (Strg Y)" onClick={editor.redo}>
            <Redo2 size={16} />
          </button>
          <span className="dg-tools-sep" />
          <button type="button" className={`icon-btn${tool === "pan" ? " active" : ""}`} aria-pressed={tool === "pan"} aria-label="Ansicht verschieben" title="Ansicht verschieben (oder Leertaste halten)" onClick={() => setTool((t) => (t === "pan" ? "select" : "pan"))}>
            <Hand size={16} />
          </button>
          <button type="button" className={`icon-btn${snapOn ? " active" : ""}`} aria-pressed={snapOn} aria-label="Am Raster ausrichten" title="Am Raster ausrichten (Alt beim Ziehen hebt es kurz auf)" onClick={toggleSnap}>
            <Grid3x3 size={16} />
          </button>
          <span className="dg-tools-sep" />
          <SecondaryButton className="dg-icon-only" aria-label="Anordnen" title="Anordnen: als Baum, von oben nach unten oder von links nach rechts" onClick={(e) => openMenu(e, arrangeItems)} disabled={doc.nodes.length < 2}>
            <Workflow size={16} />
          </SecondaryButton>
          <SecondaryButton className="dg-icon-only" aria-label="Exportieren" title="Exportieren als Bild oder Grafik" onClick={(e) => openMenu(e, exportItems)} disabled={doc.nodes.length === 0}>
            <Download size={16} />
          </SecondaryButton>
        </div>
      </header>

      <div className="dg-wrap">
        <DiagramCanvas ref={canvas} editor={editor} commands={commands} selection={selection} setSelection={select} snapOn={snapOn} tool={tool} editing={editing} setEditing={setEditing} onMenu={onMenu} linkInfo={linkInfo} onOpenLink={(n) => void openLink(n)} />

        {showInspector && (
          <Inspector editor={editor} commands={commands} selection={selection} links={links} onEditLink={setLinkFor} onOpenLink={(n) => void openLink(n)} onClose={() => setInspectorClosed(true)} />
        )}

        <StrategyRules strategyId={diagram.id} />

        {(editor.save === "error" || notice) && (
          <div className="dg-banner error" role="alert">
            <span>{notice ?? `Speichern ist fehlgeschlagen: ${editor.saveError ?? ""}`}</span>
            {editor.save === "error" && (
              <SecondaryButton className="sm" onClick={editor.retrySave}>
                Erneut versuchen
              </SecondaryButton>
            )}
            {notice && (
              <button type="button" className="icon-btn" aria-label="Meldung schließen" onClick={() => setNotice(null)}>
                <X size={14} />
              </button>
            )}
          </div>
        )}
      </div>

      {menu && <ContextMenu x={menu.x} y={menu.y} items={menu.items} onClose={() => setMenu(null)} />}

      {linkFor && doc.nodes.some((n) => n.id === linkFor) && (
        <LinkModal link={doc.nodes.find((n) => n.id === linkFor)?.link ?? null} notes={links.notes} pages={links.pages} onSave={saveLink} onClose={() => setLinkFor(null)} />
      )}
    </>
  );
}
