import { useState } from "react";
import { Copy, Pencil, Plus, Search, Trash2 } from "lucide-react";
import { Button } from "../components/ui/Button";
import { ContextMenu, type ContextMenuItem } from "../components/ui/ContextMenu";
import { DiagramModal } from "../components/diagrams/DiagramModal";
import { DiagramWorkspace } from "../components/diagrams/DiagramWorkspace";
import { LocalOnlyBadge } from "../components/sync/LocalOnly";
import { duplicateDiagram } from "../lib/api/diagrams";
import { counts, nodeLabel, type Diagram } from "../lib/diagrams";
import { formatNoteTime } from "../lib/notes";
import { useOpenTarget } from "../lib/openTarget";
import { useDiagrams } from "../lib/useDiagrams";
import "./DiagramsView.css";

export function DiagramsView() {
  const { diagrams, loaded, error } = useDiagrams();
  const [activeId, setActiveId] = useState<number | null>(null);
  const [query, setQuery] = useState("");
  const [dialog, setDialog] = useState<{ kind: "new" } | { kind: "edit"; diagram: Diagram } | null>(null);
  const [menu, setMenu] = useState<{ x: number; y: number; items: ContextMenuItem[] } | null>(null);
  const [actionError, setActionError] = useState<string | null>(null);

  // Aus der Suche: Diagramm öffnen
  useOpenTarget("diagram", (t) => {
    setActiveId(t.id);
    setQuery("");
  });

  const active = diagrams.find((d) => d.id === activeId) ?? diagrams[0] ?? null;
  const needle = query.trim().toLowerCase();
  const list = diagrams.filter((d) => !needle || d.title.toLowerCase().includes(needle) || d.nodes.some((n) => nodeLabel(n).toLowerCase().includes(needle)));

  const openMenu = (e: React.MouseEvent, d: Diagram) => {
    e.preventDefault();
    setActiveId(d.id);
    setMenu({
      x: e.clientX,
      y: e.clientY,
      items: [
        { label: "Umbenennen", icon: Pencil, onClick: () => setDialog({ kind: "edit", diagram: d }) },
        {
          label: "Duplizieren",
          icon: Copy,
          onClick: () =>
            void duplicateDiagram(d.id)
              .then(setActiveId)
              .catch((err) => setActionError(String(err))),
        },
        { label: "Löschen", icon: Trash2, danger: true, divider: true, onClick: () => setDialog({ kind: "edit", diagram: d }) },
      ],
    });
  };

  return (
    <div className="dgv-layout">
      <section className="dgv-list-pane">
        <header className="dgv-list-head">
          <div className="page-title-row">
            <h1 className="page-title">Diagramme</h1>
            <Button className="sm" onClick={() => setDialog({ kind: "new" })}>
              <Plus size={14} />
              Neu
            </Button>
          </div>
          <label className="input">
            <Search size={14} />
            <input placeholder="Diagramme durchsuchen …" value={query} onChange={(e) => setQuery(e.target.value)} />
          </label>
        </header>

        <ul className="dgv-list">
          {list.map((d) => (
            <li key={d.id}>
              <button type="button" className={`dgv-item${d.id === active?.id ? " active" : ""}`} onClick={() => setActiveId(d.id)} onContextMenu={(e) => openMenu(e, d)}>
                <span className="dgv-item-title">
                  {d.title}
                  {d.localOnly && <LocalOnlyBadge />}
                </span>
                <span className="dgv-item-meta">
                  <span>{counts(d)}</span>
                  <span>{formatNoteTime(d.updatedAt)}</span>
                </span>
              </button>
            </li>
          ))}
          {loaded && list.length === 0 && <li className="dgv-empty muted">{diagrams.length === 0 ? "Noch keine Diagramme." : "Keine Diagramme gefunden."}</li>}
        </ul>
      </section>

      <section className="dgv-main">
        {(error || actionError) && <p className="field-error dgv-error">{error ?? actionError}</p>}
        {active ? (
          <DiagramWorkspace key={active.id} diagram={active} onEditDiagram={() => setDialog({ kind: "edit", diagram: active })} />
        ) : (
          loaded && (
            <div className="dgv-blank">
              <h2>Dein erstes Diagramm</h2>
              <p className="muted">Zeichne Organigramme, Abläufe, Netzwerke oder Wirkungsketten: mit freien Formen, Rahmen und Verbindungen, die du beschriften und einfärben kannst.</p>
              <Button onClick={() => setDialog({ kind: "new" })}>
                <Plus size={16} />
                Diagramm anlegen
              </Button>
            </div>
          )
        )}
      </section>

      {dialog?.kind === "new" && <DiagramModal onCreated={setActiveId} onClose={() => setDialog(null)} />}
      {dialog?.kind === "edit" && <DiagramModal diagram={dialog.diagram} onClose={() => setDialog(null)} onDeleted={() => setActiveId(null)} />}
      {menu && <ContextMenu x={menu.x} y={menu.y} items={menu.items} onClose={() => setMenu(null)} />}
    </div>
  );
}
