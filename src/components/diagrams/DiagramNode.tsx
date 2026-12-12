import { memo, useEffect, useRef, type PointerEvent as ReactPointerEvent } from "react";
import type { DNode, Side } from "../../lib/diagrams";
import { SIDES } from "../../lib/diagramGeometry";
import { LINK_ICON } from "../../lib/diagramLinks";
import { iconById } from "./icons";

interface NodeViewProps {
  node: DNode;
  selected: boolean;
  /** Das Element wird gerade umbenannt */
  editing: boolean;
  /** Nur wenn dieses Element das Ziel einer Verbindung unter dem Zeiger ist */
  dropTarget: boolean;
  onPointerDown: (e: ReactPointerEvent<HTMLDivElement>, node: DNode) => void;
  onDoubleClick: (node: DNode) => void;
  onContextMenu: (e: React.MouseEvent, node: DNode) => void;
  onConnectStart: (e: ReactPointerEvent<HTMLElement>, node: DNode, side: Side) => void;
  onEditDone: (node: DNode, title: string | null) => void;
  /** Name des Ziels, wenn das Element einen Verweis hat */
  linkTitle: string | null;
  /** Das Ziel des Verweises gibt es nicht mehr */
  linkBroken: boolean;
  onOpenLink: (node: DNode) => void;
}

/** Die Fläche hinter dem Text: eine eigene Zeichnung für Formen, die CSS allein nicht kann (Raute) oder mit Rand und Füllung braucht. */
function ShapeBackground({ node }: { node: DNode }) {
  const { w, h } = node;
  const inset = 0.75;
  if (node.shape === "ellipse") return <ellipse cx={w / 2} cy={h / 2} rx={w / 2 - inset} ry={h / 2 - inset} />;
  if (node.shape === "diamond") return <polygon points={`${w / 2},${inset} ${w - inset},${h / 2} ${w / 2},${h - inset} ${inset},${h / 2}`} strokeLinejoin="round" />;
  if (node.shape === "pill") return <rect x={inset} y={inset} width={w - inset * 2} height={h - inset * 2} rx={Math.min(h / 2, w / 2)} />;
  return <rect x={inset} y={inset} width={w - inset * 2} height={h - inset * 2} rx={node.shape === "note" ? 4 : 8} />;
}

/** Ein Element der Zeichenfläche. Gezeichnet wird in HTML, damit Text umbricht und sich bearbeiten lässt. */
export const NodeView = memo(function NodeView({ node, selected, editing, dropTarget, onPointerDown, onDoubleClick, onContextMenu, onConnectStart, onEditDone, linkTitle, linkBroken, onOpenLink }: NodeViewProps) {
  const Icon = iconById(node.icon);
  const input = useRef<HTMLTextAreaElement>(null);
  const finished = useRef(false);

  useEffect(() => {
    if (!editing) return;
    finished.current = false;
    input.current?.focus();
    input.current?.select();
  }, [editing]);

  const finish = (save: boolean) => {
    if (finished.current) return;
    finished.current = true;
    onEditDone(node, save ? (input.current?.value ?? node.title) : null);
  };

  const hasBackground = node.shape !== "card" && node.shape !== "text" && node.shape !== "frame";
  const title = editing ? (
    <textarea
      ref={input}
      className="dg-title-input"
      defaultValue={node.title}
      rows={1}
      maxLength={300}
      aria-label="Titel"
      placeholder={node.shape === "text" ? "Text" : "Titel"}
      onPointerDown={(e) => e.stopPropagation()}
      onDoubleClick={(e) => e.stopPropagation()}
      onBlur={() => finish(true)}
      onKeyDown={(e) => {
        e.stopPropagation();
        if (e.key === "Escape") finish(false);
        else if (e.key === "Enter" && !e.shiftKey) {
          e.preventDefault();
          finish(true);
        }
      }}
    />
  ) : node.title ? (
    <span className="dg-title">{node.title}</span>
  ) : (
    <span className="dg-title placeholder">{node.shape === "text" ? "Text" : node.shape === "frame" ? "Rahmen" : "Ohne Titel"}</span>
  );

  return (
    <div
      className={`dg-node dg-${node.shape}${selected ? " selected" : ""}${editing ? " editing" : ""}${node.link ? " has-link" : ""}${dropTarget ? " drop" : ""}`}
      data-node-id={node.id}
      data-color={node.color}
      style={{ left: node.x, top: node.y, width: node.w, height: node.h }}
      onPointerDown={(e) => onPointerDown(e, node)}
      onDoubleClick={(e) => {
        e.stopPropagation();
        onDoubleClick(node);
      }}
      onContextMenu={(e) => onContextMenu(e, node)}
    >
      {hasBackground && (
        <svg className="dg-shape" width={node.w} height={node.h} aria-hidden>
          <ShapeBackground node={node} />
        </svg>
      )}

      {node.shape === "card" ? (
        <div className="dg-card-body">
          {Icon && (
            <span className="dg-card-icon" aria-hidden>
              <Icon size={16} />
            </span>
          )}
          <div className="dg-card-text">
            {title}
            {node.symbol && <span className="dg-symbol">{node.symbol}</span>}
          </div>
        </div>
      ) : node.shape === "frame" ? (
        <div className="dg-frame-head">
          {Icon && <Icon size={13} aria-hidden />}
          {title}
        </div>
      ) : (
        <div className="dg-body">
          {Icon && <Icon size={node.shape === "text" ? 16 : 18} aria-hidden />}
          {title}
          {node.symbol && <span className="dg-symbol">{node.symbol}</span>}
        </div>
      )}

      {/* Verweis: ein Klick auf das Symbol öffnet das Ziel */}
      {node.link &&
        (() => {
          const LinkIcon = LINK_ICON[node.link.kind];
          const label = linkBroken ? (linkTitle ?? "Das Ziel gibt es nicht mehr") : `Öffnen: ${linkTitle ?? ""}`;
          return (
            <button
              type="button"
              className={`dg-link${linkBroken ? " broken" : ""}`}
              title={label}
              aria-label={label}
              onPointerDown={(e) => e.stopPropagation()}
              onDoubleClick={(e) => e.stopPropagation()}
              onClick={(e) => {
                e.stopPropagation();
                onOpenLink(node);
              }}
            >
              <LinkIcon size={11} />
            </button>
          );
        })()}

      {/* Anschlusspunkte: von hier aus wird verbunden */}
      {node.shape !== "frame" &&
        SIDES.map((side) => (
          <span
            key={side}
            className={`dg-dot dg-dot-${side}`}
            data-side={side}
            title="Ziehen, um zu verbinden"
            onPointerDown={(e) => {
              e.stopPropagation();
              e.preventDefault();
              onConnectStart(e, node, side);
            }}
          />
        ))}
    </div>
  );
});
