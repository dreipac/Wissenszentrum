import { useEffect, useMemo, useState } from "react";
import { ExternalLink, Link as LinkIcon, AlignCenterHorizontal, AlignCenterVertical, AlignEndHorizontal, AlignEndVertical, AlignStartHorizontal, AlignStartVertical, ArrowLeftRight, ArrowDownToLine, ArrowUpToLine, Copy, Link2, Trash2, X } from "lucide-react";
import { SecondaryButton } from "../ui/SecondaryButton";
import {
  ARROW_LABEL,
  COLORS,
  COLOR_LABEL,
  EDGE_LABELS,
  LINE_LABEL,
  SHAPES,
  SHAPE_LABEL,
  type ArrowKind,
  type ColorId,
  type DEdge,
  type DNode,
  type LineKind,
  type Polarity,
  type Shape,
} from "../../lib/diagrams";
import { patchEdges, patchNodes } from "../../lib/diagramOps";
import { loadTradingState } from "../../lib/api/trading";
import { onChange } from "../../lib/changes";
import { useNavigate } from "../../lib/navigation";
import type { Trade } from "../../lib/trading";
import { LINK_ICON, LINK_LABEL, type DiagramLinks } from "../../lib/diagramLinks";
import { DIAGRAM_ICONS, iconById } from "./icons";
import type { DiagramCommands } from "./useDiagramCommands";
import type { DiagramEditor } from "./useDiagramEditor";

interface InspectorProps {
  editor: DiagramEditor;
  commands: DiagramCommands;
  selection: ReadonlySet<string>;
  links: DiagramLinks;
  /** Öffnet den Dialog zum Festlegen des Verweises eines Elements */
  onEditLink: (nodeId: string) => void;
  onOpenLink: (node: DNode) => void;
  onClose: () => void;
}

/** Positionen und Orders aus dem Trading, damit Elemente mit Handelssymbol ihre Verknüpfung zeigen können. */
function useTradeRefs(): Pick<Trade, "symbol" | "status">[] {
  const [trades, setTrades] = useState<Pick<Trade, "symbol" | "status">[]>([]);
  useEffect(() => {
    const load = () =>
      loadTradingState()
        .then((s) => setTrades(s.trades.map((t) => ({ symbol: t.symbol, status: t.status }))))
        .catch(() => setTrades([]));
    void load();
    return onChange("trading", load);
  }, []);
  return trades;
}

/** Kleine Zeichnung der Form für die Auswahl. */
function ShapeGlyph({ shape }: { shape: Shape }) {
  const common = { fill: "none", stroke: "currentColor", strokeWidth: 1.5, strokeLinejoin: "round" as const };
  return (
    <svg width="30" height="20" viewBox="0 0 30 20" aria-hidden>
      {shape === "card" && (
        <>
          <rect x="3" y="3" width="24" height="14" rx="3" {...common} />
          <circle cx="9" cy="10" r="2" {...common} />
          <path d="M14 8.5h9M14 11.5h6" {...common} strokeLinecap="round" />
        </>
      )}
      {shape === "rect" && <rect x="3" y="4" width="24" height="12" rx="2" {...common} />}
      {shape === "pill" && <rect x="3" y="5" width="24" height="10" rx="5" {...common} />}
      {shape === "ellipse" && <ellipse cx="15" cy="10" rx="12" ry="7" {...common} />}
      {shape === "diamond" && <path d="M15 2l12 8-12 8-12-8z" {...common} />}
      {shape === "note" && <path d="M4 3h22v10l-5 5H4z M21 18v-5h5" {...common} />}
      {shape === "text" && <path d="M9 5h12M15 5v11" {...common} strokeLinecap="round" />}
      {shape === "frame" && <rect x="3" y="3" width="24" height="14" rx="3" {...common} strokeDasharray="3 2.5" />}
    </svg>
  );
}

function Swatches({ value, onPick, label }: { value: ColorId; onPick: (c: ColorId) => void; label: string }) {
  return (
    <div className="dg-swatches" role="radiogroup" aria-label={label}>
      {COLORS.map((c) => (
        <button
          key={c || "none"}
          type="button"
          role="radio"
          aria-checked={value === c}
          aria-label={COLOR_LABEL[c]}
          title={COLOR_LABEL[c]}
          className={`dg-swatch${c === "" ? " none" : ""}${value === c ? " active" : ""}`}
          style={c ? { backgroundColor: `var(--bucket-${c})` } : undefined}
          onClick={() => onPick(c)}
        />
      ))}
    </div>
  );
}

function Seg<T extends string>({ value, options, onChange, label }: { value: T; options: { id: T; label: string }[]; onChange: (v: T) => void; label: string }) {
  return (
    <div className="segmented dg-seg" role="radiogroup" aria-label={label}>
      {options.map((o) => (
        <button key={o.id} type="button" role="radio" aria-checked={value === o.id} className={value === o.id ? "active" : ""} onClick={() => onChange(o.id)}>
          {o.label}
        </button>
      ))}
    </div>
  );
}

interface NodePanelProps {
  node: DNode;
  editor: DiagramEditor;
  commands: DiagramCommands;
  links: DiagramLinks;
  onEditLink: (nodeId: string) => void;
  onOpenLink: (node: DNode) => void;
}

function NodePanel({ node, editor, commands, links, onEditLink, onOpenLink }: NodePanelProps) {
  const trades = useTradeRefs();
  const navigate = useNavigate();
  const [iconsOpen, setIconsOpen] = useState(false);
  const Icon = iconById(node.icon);
  const patch = (p: Partial<DNode>) => editor.commit(patchNodes(editor.docRef.current, [node.id], p));
  // Beim Tippen folgt das Dokument sofort, in den Verlauf kommt aber ein einziger Schritt je Feld
  const typing = (p: Partial<DNode>) => editor.live(patchNodes(editor.docRef.current, [node.id], p));

  const related = node.symbol ? trades.filter((t) => t.symbol.toUpperCase() === node.symbol) : [];
  const open = related.filter((t) => t.status === "open").length;
  const orders = related.filter((t) => t.status === "order").length;
  const closed = related.filter((t) => t.status === "closed").length;
  const summary = [open > 0 && `${open} ${open === 1 ? "Position" : "Positionen"}`, orders > 0 && `${orders} ${orders === 1 ? "Order" : "Orders"}`, closed > 0 && `${closed} geschlossen`].filter(Boolean).join(" · ");
  const symbols = useMemo(() => [...new Set(trades.map((t) => t.symbol.toUpperCase()))].sort(), [trades]);

  return (
    <>
      <div className="field">
        <label htmlFor="dg-title">{node.shape === "text" || node.shape === "note" ? "Text" : "Titel"}</label>
        <textarea
          id="dg-title"
          className="field-control dg-textarea"
          rows={2}
          maxLength={300}
          value={node.title}
          placeholder={node.shape === "text" ? "Text" : "Titel"}
          onFocus={editor.begin}
          onBlur={editor.end}
          onChange={(e) => typing({ title: e.target.value })}
        />
      </div>

      <div className="field">
        <span className="field-label">Form</span>
        <div className="dg-shapes" role="radiogroup" aria-label="Form">
          {SHAPES.map((s) => (
            <button key={s} type="button" role="radio" aria-checked={node.shape === s} title={SHAPE_LABEL[s]} className={`dg-shape-btn${node.shape === s ? " active" : ""}`} onClick={() => patch({ shape: s })}>
              <ShapeGlyph shape={s} />
              <span>{SHAPE_LABEL[s]}</span>
            </button>
          ))}
        </div>
      </div>

      <div className="field">
        <span className="field-label">Farbe</span>
        <Swatches value={node.color} label="Farbe" onPick={(c) => patch({ color: c })} />
      </div>

      <div className="field">
        <span className="field-label">Symbol</span>
        <button type="button" className="dg-icon-toggle" aria-expanded={iconsOpen} onClick={() => setIconsOpen((o) => !o)}>
          {Icon ? <Icon size={16} /> : <span className="dg-icon-none">–</span>}
          <span>{DIAGRAM_ICONS.find((i) => i.id === node.icon)?.label ?? "Kein Symbol"}</span>
        </button>
        {iconsOpen && (
          <div className="dg-icons" role="listbox" aria-label="Symbole">
            <button type="button" role="option" aria-selected={node.icon === ""} className={`dg-icon-option${node.icon === "" ? " active" : ""}`} title="Kein Symbol" onClick={() => patch({ icon: "" })}>
              <X size={15} />
            </button>
            {DIAGRAM_ICONS.map(({ id, label, Icon: I }) => (
              <button key={id} type="button" role="option" aria-selected={node.icon === id} className={`dg-icon-option${node.icon === id ? " active" : ""}`} title={label} onClick={() => patch({ icon: id })}>
                <I size={16} />
              </button>
            ))}
          </div>
        )}
      </div>

      {node.shape !== "text" && node.shape !== "frame" && (
        <div className="field">
          <label htmlFor="dg-note">Notiz</label>
          <textarea
            id="dg-note"
            className="field-control dg-textarea"
            rows={3}
            maxLength={5000}
            value={node.text}
            placeholder="Was ist hier wichtig?"
            onFocus={editor.begin}
            onBlur={editor.end}
            onChange={(e) => typing({ text: e.target.value })}
          />
        </div>
      )}

      <div className="field">
        <span className="field-label">Verweis</span>
        <div className="dg-linkrow">
          <button type="button" className="dg-icon-toggle dg-link-toggle" title={node.link ? "Verweis ändern" : "Verweis hinzufügen"} onClick={() => onEditLink(node.id)}>
            {node.link ? <LinkTarget link={node.link} links={links} /> : (
              <>
                <LinkIcon size={16} />
                <span className="dg-link-text">Verweis hinzufügen …</span>
              </>
            )}
          </button>
          {node.link && (
            <button type="button" className="icon-btn" title="Verweis öffnen" aria-label="Verweis öffnen" onClick={() => onOpenLink(node)}>
              <ExternalLink size={15} />
            </button>
          )}
        </div>
        {node.link && <span className="field-hint">Ein Klick auf das Symbol am Element öffnet das Ziel.</span>}
      </div>

      {node.shape !== "frame" && (
        <div className="field">
          <label htmlFor="dg-symbol">Handelssymbol (optional)</label>
          <input
            id="dg-symbol"
            className="field-control"
            list="dg-symbol-list"
            maxLength={30}
            value={node.symbol}
            placeholder="z. B. BLK"
            onFocus={editor.begin}
            onBlur={editor.end}
            onChange={(e) => typing({ symbol: e.target.value })}
          />
          <datalist id="dg-symbol-list">
            {symbols.map((s) => (
              <option key={s} value={s} />
            ))}
          </datalist>
          <span className="field-hint">Verknüpft das Element mit deinen Positionen und Orders im Trading.</span>
          {node.symbol && (
            <div className="dg-linked">
              <span className="tr-badge">{node.symbol}</span>
              <span className="muted">{summary || "Keine Positionen"}</span>
              {related.length > 0 && (
                <SecondaryButton className="sm" onClick={() => navigate("trading")}>
                  Im Trading öffnen
                </SecondaryButton>
              )}
            </div>
          )}
        </div>
      )}

      <div className="dg-actions">
        {node.shape !== "frame" && (
          <>
            <SecondaryButton className="sm" onClick={() => commands.bringToFront()}>
              <ArrowUpToLine size={14} />
              Nach vorne
            </SecondaryButton>
            <SecondaryButton className="sm" onClick={() => commands.sendToBack()}>
              <ArrowDownToLine size={14} />
              Nach hinten
            </SecondaryButton>
          </>
        )}
        <SecondaryButton className="sm" onClick={() => commands.duplicate()}>
          <Copy size={14} />
          Duplizieren
        </SecondaryButton>
        <SecondaryButton className="sm danger" onClick={() => commands.remove()}>
          <Trash2 size={14} />
          Löschen
        </SecondaryButton>
      </div>
    </>
  );
}

function EdgePanel({ edges, editor, commands }: { edges: DEdge[]; editor: DiagramEditor; commands: DiagramCommands }) {
  const first = edges[0];
  const ids = edges.map((e) => e.id);
  const many = edges.length > 1;
  const patch = (p: Partial<DEdge>) => editor.commit(patchEdges(editor.docRef.current, ids, p));
  const typing = (p: Partial<DEdge>) => editor.live(patchEdges(editor.docRef.current, ids, p));
  const same = <K extends keyof DEdge>(key: K): DEdge[K] | undefined => (edges.every((e) => e[key] === first[key]) ? first[key] : undefined);

  return (
    <>
      {!many && (
        <div className="field">
          <label htmlFor="dg-label">Beschriftung</label>
          <input
            id="dg-label"
            className="field-control"
            maxLength={80}
            value={first.label}
            placeholder="z. B. führt zu"
            onFocus={editor.begin}
            onBlur={editor.end}
            onChange={(e) => typing({ label: e.target.value })}
          />
          <div className="dg-chips">
            {EDGE_LABELS.map((l) => (
              <button key={l} type="button" className={`dg-chip${first.label === l ? " active" : ""}`} onClick={() => patch({ label: l })}>
                {l}
              </button>
            ))}
          </div>
        </div>
      )}

      <div className="field">
        <span className="field-label">Linie</span>
        <Seg<LineKind> label="Linienart" value={same("line") ?? ("" as LineKind)} options={(Object.keys(LINE_LABEL) as LineKind[]).map((k) => ({ id: k, label: LINE_LABEL[k] }))} onChange={(v) => patch({ line: v })} />
      </div>

      <div className="field">
        <span className="field-label">Pfeil</span>
        <Seg<ArrowKind> label="Pfeilspitze" value={same("arrow") ?? ("" as ArrowKind)} options={(["end", "start", "both", "none"] as ArrowKind[]).map((k) => ({ id: k, label: ARROW_LABEL[k] }))} onChange={(v) => patch({ arrow: v })} />
      </div>

      <div className="field">
        <span className="field-label">Strich</span>
        <Seg<"solid" | "dash"> label="Strichart" value={same("dash") === undefined ? ("" as "solid") : same("dash") ? "dash" : "solid"} options={[{ id: "solid", label: "Durchgezogen" }, { id: "dash", label: "Gestrichelt" }]} onChange={(v) => patch({ dash: v === "dash" })} />
      </div>

      <div className="field">
        <span className="field-label">Wirkung</span>
        <Seg<Polarity | "neutral">
          label="Wirkung"
          value={same("polarity") === undefined ? ("" as "neutral") : (same("polarity") || "neutral")}
          options={[{ id: "neutral", label: "Neutral" }, { id: "positive", label: "+ verstärkt" }, { id: "negative", label: "− bremst" }]}
          onChange={(v) => patch({ polarity: v === "neutral" ? "" : v })}
        />
      </div>

      <div className="field">
        <span className="field-label">Farbe</span>
        <Swatches value={same("color") ?? ("" as ColorId)} label="Farbe der Linie" onPick={(c) => patch({ color: c })} />
        <span className="field-hint">Ohne Farbe richtet sie sich nach der Wirkung.</span>
      </div>

      <div className="dg-actions">
        {!many && (
          <SecondaryButton className="sm" onClick={() => commands.flip(first.id)}>
            <ArrowLeftRight size={14} />
            Richtung umkehren
          </SecondaryButton>
        )}
        <SecondaryButton className="sm danger" onClick={() => commands.remove()}>
          <Trash2 size={14} />
          Löschen
        </SecondaryButton>
      </div>
    </>
  );
}

function MultiPanel({ nodes, editor, commands }: { nodes: DNode[]; editor: DiagramEditor; commands: DiagramCommands }) {
  const ids = nodes.map((n) => n.id);
  const color = nodes.length > 0 && nodes.every((n) => n.color === nodes[0].color) ? nodes[0].color : ("" as ColorId);
  const align = [
    { mode: "left", icon: AlignStartVertical, label: "Links ausrichten" },
    { mode: "hcenter", icon: AlignCenterVertical, label: "Waagerecht zentrieren" },
    { mode: "right", icon: AlignEndVertical, label: "Rechts ausrichten" },
    { mode: "top", icon: AlignStartHorizontal, label: "Oben ausrichten" },
    { mode: "vcenter", icon: AlignCenterHorizontal, label: "Senkrecht zentrieren" },
    { mode: "bottom", icon: AlignEndHorizontal, label: "Unten ausrichten" },
  ] as const;

  return (
    <>
      {nodes.length > 1 && (
        <div className="field">
          <span className="field-label">Ausrichten</span>
          <div className="dg-align">
            {align.map(({ mode, icon: I, label }) => (
              <button key={mode} type="button" className="icon-btn" title={label} aria-label={label} onClick={() => commands.align(mode)}>
                <I size={16} />
              </button>
            ))}
          </div>
          {nodes.length > 2 && (
            <div className="dg-align">
              <SecondaryButton className="sm" onClick={() => commands.distribute("h")}>
                Waagerecht verteilen
              </SecondaryButton>
              <SecondaryButton className="sm" onClick={() => commands.distribute("v")}>
                Senkrecht verteilen
              </SecondaryButton>
            </div>
          )}
        </div>
      )}

      {nodes.length > 0 && (
        <div className="field">
          <span className="field-label">Farbe</span>
          <Swatches value={color} label="Farbe" onPick={(c) => editor.commit(patchNodes(editor.docRef.current, ids, { color: c }))} />
        </div>
      )}

      <div className="dg-actions">
        {nodes.length === 2 && (
          <SecondaryButton className="sm" onClick={() => commands.connectSelected()}>
            <Link2 size={14} />
            Verbinden
          </SecondaryButton>
        )}
        <SecondaryButton className="sm" onClick={() => commands.duplicate()}>
          <Copy size={14} />
          Duplizieren
        </SecondaryButton>
        <SecondaryButton className="sm danger" onClick={() => commands.remove()}>
          <Trash2 size={14} />
          Löschen
        </SecondaryButton>
      </div>
    </>
  );
}

/** Seitenleiste mit den Eigenschaften der Auswahl: ein Element, eine oder mehrere Verbindungen oder mehrere Elemente. */
/** Art und Name des Ziels eines Verweises in einer Zeile. */
function LinkTarget({ link, links }: { link: NonNullable<DNode["link"]>; links: DiagramLinks }) {
  const Icon = LINK_ICON[link.kind];
  const target = links.resolve(link);
  return (
    <>
      <Icon size={16} />
      <span className={`dg-link-text${target.broken ? " broken" : ""}`}>
        <span className="dg-link-kind">{LINK_LABEL[link.kind]}</span>
        {target.title}
      </span>
    </>
  );
}

export function Inspector({ editor, commands, selection, links, onEditLink, onOpenLink, onClose }: InspectorProps) {
  const { doc } = editor;
  const nodes = doc.nodes.filter((n) => selection.has(n.id));
  const edges = doc.edges.filter((e) => selection.has(e.id));
  if (nodes.length + edges.length === 0) return null;

  const mode: "node" | "edge" | "multi" = nodes.length === 1 && edges.length === 0 ? "node" : nodes.length === 0 ? "edge" : "multi";
  const title =
    mode === "node"
      ? SHAPE_LABEL[nodes[0].shape]
      : mode === "edge"
        ? edges.length === 1
          ? "Verbindung"
          : `${edges.length} Verbindungen`
        : `${nodes.length + edges.length} ausgewählt`;

  return (
    <aside className="dg-inspector" aria-label="Eigenschaften" onPointerDown={(e) => e.stopPropagation()} onDoubleClick={(e) => e.stopPropagation()} onKeyDown={(e) => e.stopPropagation()}>
      <header className="dg-inspector-head">
        <span className="dg-inspector-title">{title}</span>
        <button type="button" className="icon-btn" aria-label="Schließen" onClick={onClose}>
          <X size={15} />
        </button>
      </header>
      {mode === "node" && <NodePanel key={nodes[0].id} node={nodes[0]} editor={editor} commands={commands} links={links} onEditLink={onEditLink} onOpenLink={onOpenLink} />}
      {mode === "edge" && <EdgePanel key={edges.map((e) => e.id).join()} edges={edges} editor={editor} commands={commands} />}
      {mode === "multi" && <MultiPanel nodes={nodes} editor={editor} commands={commands} />}
    </aside>
  );
}
