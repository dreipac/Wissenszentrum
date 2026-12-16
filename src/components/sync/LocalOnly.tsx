import { useState } from "react";
import { CloudOff } from "lucide-react";
import { Modal } from "../ui/Modal";
import { Button } from "../ui/Button";
import { SecondaryButton } from "../ui/SecondaryButton";
import { setDocLocalOnly } from "../../lib/api/docs";
import { descendantIds, isFolder, pageTitle, type DocPage } from "../../lib/docs";
import "./LocalOnly.css";

const WHERE = "Bleibt nur auf diesem Rechner";

/** Kleines Symbol an Einträgen, die nicht synchronisiert werden. `inherited`: durch einen Ordner darüber. */
export function LocalOnlyBadge({ inherited = false, from }: { inherited?: boolean; from?: string }) {
  const title = inherited ? `Wird nicht synchronisiert${from ? ` (Ordner „${from}“)` : ""}` : "Wird nicht synchronisiert: bleibt nur auf diesem Rechner";
  return (
    <span className={`lo-badge${inherited ? " inherited" : ""}`} title={title} aria-label={title}>
      <CloudOff size={12} />
    </span>
  );
}

interface LocalOnlyFieldProps {
  checked: boolean;
  onChange: (value: boolean) => void;
  /** Eintrag liegt unter einem Ordner, der nicht synchronisiert wird: der Schalter ist gesperrt (Name des Ordners) */
  lockedBy?: string | null;
  /** Was angelegt oder bearbeitet wird, für den Hinweis */
  noun: "Diagramm" | "Seite" | "Ordner";
  /** Der Eintrag war bisher synchronisiert (nur beim Bearbeiten) */
  wasSynced?: boolean;
}

/** Schalter „Nicht synchronisieren“ für Dialoge zum Anlegen und Bearbeiten. */
export function LocalOnlyField({ checked, onChange, lockedBy, noun, wasSynced }: LocalOnlyFieldProps) {
  const locked = lockedBy !== undefined && lockedBy !== null;
  const on = locked || checked;
  return (
    <div className={`lo-field${locked ? " locked" : ""}`}>
      <label className={`checkbox-row${locked ? " disabled" : ""}`}>
        <input type="checkbox" checked={on} disabled={locked} onChange={(e) => onChange(e.target.checked)} />
        <span className={`check${on ? " checked" : ""}`} />
        <CloudOff size={14} />
        Nicht synchronisieren
      </label>
      <p className="lo-field-hint">
        {locked ? `Vom Ordner „${lockedBy}“ übernommen.` : noun === "Ordner" ? `${WHERE}, samt Inhalt.` : `${WHERE}.`}
        {!locked && on && wasSynced && " Wird auf anderen Rechnern beim Abgleich entfernt."}
      </p>
    </div>
  );
}

interface LocalOnlyDialogProps {
  page: DocPage;
  pages: DocPage[];
  onClose: () => void;
}

/** Fragt nach, bevor eine bestehende Seite oder ein Ordner umgestellt wird („nicht synchronisieren“ an oder aus). */
export function LocalOnlyDialog({ page, pages, onClose }: LocalOnlyDialogProps) {
  const folder = isFolder(page);
  const inside = descendantIds(pages, page.id);
  const insideLocal = inside.filter((id) => pages.find((p) => p.id === id)?.localOnly).length;
  const [withChildren, setWithChildren] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const name = pageTitle(page);
  const inherited = page.localEffective && !page.localOnly;
  const turnOff = page.localOnly;
  const noun = folder ? "Ordner" : "Seite";

  const apply = async () => {
    setBusy(true);
    setError(null);
    try {
      await setDocLocalOnly(page.id, !turnOff, turnOff && withChildren);
      onClose();
    } catch (e) {
      setError(String(e));
      setBusy(false);
    }
  };

  if (inherited) {
    const from = pages.find((p) => p.id === page.localFrom);
    return (
      <Modal title="Wird nicht synchronisiert" width={460} onClose={onClose} footer={<><span className="spacer" /><Button onClick={onClose}>Verstanden</Button></>}>
        <p className="lo-warn">
          „{name}“ liegt im Ordner „{from ? pageTitle(from) : "darüber"}“, der nicht synchronisiert wird, und bleibt deshalb nur auf diesem Rechner. Stelle den Ordner um oder verschiebe {folder ? "den Ordner" : "die Seite"} aus ihm heraus (dann bleibt {folder ? "er" : "sie"} weiter lokal, bis du es hier änderst).
        </p>
      </Modal>
    );
  }

  return (
    <Modal
      title={turnOff ? "Wieder synchronisieren?" : "Nicht synchronisieren?"}
      width={480}
      onClose={onClose}
      footer={
        <>
          <span className="spacer" />
          <SecondaryButton onClick={onClose}>Abbrechen</SecondaryButton>
          <Button disabled={busy} onClick={() => void apply()}>
            {turnOff ? "Synchronisieren" : "Nicht synchronisieren"}
          </Button>
        </>
      }
    >
      <div className="lo-dialog">
        {turnOff ? (
          <p className="lo-warn">
            „{name}“ {folder && inside.length > 0 ? `samt Inhalt (${inside.length - insideLocal} ${inside.length - insideLocal === 1 ? "Eintrag" : "Einträge"}) ` : ""}wird beim nächsten Abgleich in den Abgleich-Ordner geschrieben und erscheint auf deinen anderen Rechnern.
          </p>
        ) : (
          <>
            <p className="lo-warn">
              „{name}“ {folder && inside.length > 0 ? `und alles darin (${inside.length} ${inside.length === 1 ? "Eintrag" : "Einträge"}) bleiben` : "bleibt"} nur auf diesem Rechner und {folder && inside.length > 0 ? "werden" : "wird"} nicht in den Abgleich-Ordner geschrieben. Neues in diesem {noun === "Ordner" ? "Ordner" : "Eintrag"} bleibt ebenfalls lokal.
            </p>
            <p className="lo-warn">
              <strong>Achtung:</strong> Wurde {folder ? "der Ordner" : "die Seite"} schon abgeglichen, verschwindet {folder ? "er" : "sie"} auf deinen anderen Rechnern beim nächsten Abgleich. Sichere {folder ? "den Inhalt" : "die Seite"} dort vorher, wenn du {folder ? "ihn" : "sie"} noch brauchst. Verweise darauf aus anderen Seiten und Diagrammen zeigen dort ins Leere.
            </p>
          </>
        )}
        {turnOff && folder && insideLocal > 0 && (
          <div className="field">
            <label className="checkbox-row">
              <input type="checkbox" checked={withChildren} onChange={(e) => setWithChildren(e.target.checked)} />
              <span className={`check${withChildren ? " checked" : ""}`} />
              Auch {insideLocal === 1 ? "den einen Eintrag" : `die ${insideLocal} Einträge`} darin wieder synchronisieren, die einzeln auf diesem Rechner bleiben
            </label>
          </div>
        )}
        {error && <p className="field-error">{error}</p>}
      </div>
    </Modal>
  );
}
