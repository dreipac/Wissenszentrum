import { useState } from "react";
import { Modal } from "../ui/Modal";
import { Button } from "../ui/Button";
import { SecondaryButton } from "../ui/SecondaryButton";
import { ConfirmDialog } from "../ui/ConfirmDialog";
import { createDiagram, deleteDiagram, renameDiagram, saveDiagram, setDiagramLocalOnly } from "../../lib/api/diagrams";
import { LocalOnlyField } from "../sync/LocalOnly";
import { TEMPLATES } from "../../lib/diagramTemplates";
import type { Diagram } from "../../lib/diagrams";
import "./DiagramModal.css";

interface DiagramModalProps {
  /** Ohne Angabe wird ein neues Diagramm angelegt, sonst dieses umbenannt. */
  diagram?: Diagram;
  /** Wird nach dem Anlegen mit der neuen ID aufgerufen. */
  onCreated?: (id: number) => void;
  /** Wird nach dem Löschen aufgerufen. */
  onDeleted?: () => void;
  onClose: () => void;
}

export function DiagramModal({ diagram, onCreated, onDeleted, onClose }: DiagramModalProps) {
  const editing = diagram !== undefined;
  const [title, setTitle] = useState(diagram?.title ?? "");
  const [template, setTemplate] = useState("empty");
  const [localOnly, setLocalOnly] = useState(diagram?.localOnly ?? false);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [confirmDelete, setConfirmDelete] = useState(false);

  const run = async (action: () => Promise<unknown>) => {
    setBusy(true);
    setError(null);
    try {
      await action();
      onClose();
    } catch (e) {
      setError(String(e));
      setBusy(false);
      setConfirmDelete(false);
    }
  };

  const save = () => {
    if (!title.trim()) return setError("Bitte gib einen Namen ein.");
    void run(async () => {
      if (editing) {
        await renameDiagram(diagram.id, title);
        if (localOnly !== diagram.localOnly) await setDiagramLocalOnly(diagram.id, localOnly);
        return;
      }
      const id = await createDiagram(title, localOnly);
      const chosen = TEMPLATES.find((t) => t.id === template);
      if (chosen && chosen.id !== "empty") await saveDiagram(id, chosen.build());
      onCreated?.(id);
    });
  };

  return (
    <Modal
      title={editing ? "Diagramm bearbeiten" : "Neues Diagramm"}
      width={editing ? 480 : 560}
      onClose={onClose}
      footer={
        <>
          {editing && (
            <SecondaryButton className="danger" disabled={busy} onClick={() => setConfirmDelete(true)}>
              Löschen
            </SecondaryButton>
          )}
          <span className="spacer" />
          <SecondaryButton onClick={onClose}>Abbrechen</SecondaryButton>
          <Button disabled={busy} onClick={save}>
            {editing ? "Speichern" : "Diagramm erstellen"}
          </Button>
        </>
      }
    >
      <div className="field">
        <label htmlFor="diagram-title">Name</label>
        <input
          id="diagram-title"
          className="field-control"
          value={title}
          autoFocus
          maxLength={120}
          placeholder="z. B. Organigramm Technik"
          onChange={(e) => setTitle(e.target.value)}
          onKeyDown={(e) => e.key === "Enter" && save()}
        />
      </div>

      <LocalOnlyField checked={localOnly} onChange={setLocalOnly} noun="Diagramm" wasSynced={editing && !diagram.localOnly} />

      {!editing && (
        <div className="field">
          <span className="field-label" id="diagram-template-label">
            Vorlage
          </span>
          <div className="dgm-templates" role="radiogroup" aria-labelledby="diagram-template-label">
            {TEMPLATES.map((t) => (
              <button key={t.id} type="button" role="radio" aria-checked={template === t.id} className={`dgm-template${template === t.id ? " active" : ""}`} onClick={() => setTemplate(t.id)}>
                <span className="dgm-template-name">{t.label}</span>
                <span className="dgm-template-hint">{t.hint}</span>
              </button>
            ))}
          </div>
        </div>
      )}

      {error && <p className="field-error">{error}</p>}

      {confirmDelete && diagram && (
        <ConfirmDialog
          title="Diagramm löschen?"
          message={
            diagram.nodes.length === 0
              ? `„${diagram.title}“ ist leer und wird entfernt.`
              : `„${diagram.title}“ wird samt ${diagram.nodes.length} Elementen und ${diagram.edges.length} ${diagram.edges.length === 1 ? "Verbindung" : "Verbindungen"} dauerhaft gelöscht. Regeln im Logbuch bleiben als Einträge bestehen, verlieren aber die Zuordnung. Positionen und Orders im Trading bleiben unberührt.`
          }
          busy={busy}
          onConfirm={() =>
            void run(async () => {
              await deleteDiagram(diagram.id);
              onDeleted?.();
            })
          }
          onCancel={() => setConfirmDelete(false)}
        />
      )}
    </Modal>
  );
}
