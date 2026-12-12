import { useMemo, useState } from "react";
import { Search } from "lucide-react";
import { Modal } from "../ui/Modal";
import { Button } from "../ui/Button";
import { SecondaryButton } from "../ui/SecondaryButton";
import { buildTree, isFolder, pageTitle, type DocNode, type DocPage } from "../../lib/docs";
import type { DiagramLink, LinkKind } from "../../lib/diagrams";
import { docPath, LINK_ICON, LINK_KINDS, LINK_LABEL, normalizeUrl } from "../../lib/diagramLinks";
import { formatNoteTime, noteTitle, type Note } from "../../lib/notes";
import "./LinkModal.css";

interface LinkModalProps {
  /** Der bisherige Verweis; ohne Angabe wird ein neuer festgelegt */
  link: DiagramLink | null;
  notes: Note[];
  pages: DocPage[];
  /** `null` entfernt den Verweis */
  onSave: (link: DiagramLink | null) => void;
  onClose: () => void;
}

interface Item {
  id: number;
  title: string;
  sub: string;
}

/** Die Seiten und Ordner der Dokumentation in der Reihenfolge des Baums. */
function flatten(nodes: DocNode[]): DocPage[] {
  return nodes.flatMap((n) => [n.page, ...flatten(n.children)]);
}

const WEB = /^(https?:\/\/|mailto:)\S+$/i;

const KIND_HINT: Record<LinkKind, string> = {
  note: "Eine deiner Notizen",
  doc: "Eine Seite der Dokumentation",
  folder: "Ein Ordner der Dokumentation",
  url: "Eine Adresse im Netz",
};

/** Dialog zum Festlegen eines Verweises: erst die Art, dann das Ziel aus einer Liste (oder die Adresse). */
export function LinkModal({ link, notes, pages, onSave, onClose }: LinkModalProps) {
  const [kind, setKind] = useState<LinkKind>(link?.kind ?? "note");
  // Pro Art merkt sich der Dialog die Wahl, damit ein Hin- und Herschalten nichts verwirft
  const [ids, setIds] = useState<Record<"note" | "doc" | "folder", number | null>>({
    note: link?.kind === "note" ? link.id : null,
    doc: link?.kind === "doc" ? link.id : null,
    folder: link?.kind === "folder" ? link.id : null,
  });
  const [url, setUrl] = useState(link?.kind === "url" ? link.url : "");
  const [query, setQuery] = useState("");
  const [error, setError] = useState<string | null>(null);

  const items: Item[] = useMemo(() => {
    if (kind === "url") return [];
    if (kind === "note") return notes.map((n) => ({ id: n.id, title: noteTitle(n), sub: [n.folder, formatNoteTime(n.updatedAt)].filter(Boolean).join(" · ") }));
    const byId = new Map(pages.map((p) => [p.id, p]));
    return flatten(buildTree(pages))
      .filter((p) => isFolder(p) === (kind === "folder"))
      .map((p) => ({ id: p.id, title: pageTitle(p), sub: docPath(p, byId) || "Oberste Ebene" }));
  }, [kind, notes, pages]);

  const needle = query.trim().toLowerCase();
  const shown = items.filter((i) => !needle || i.title.toLowerCase().includes(needle) || i.sub.toLowerCase().includes(needle));
  const picked = kind === "url" ? null : ids[kind];

  const changeKind = (next: LinkKind) => {
    setKind(next);
    setQuery("");
    setError(null);
  };

  const save = () => {
    if (kind === "url") {
      const full = normalizeUrl(url);
      if (!full) return setError("Bitte gib eine Adresse ein.");
      if (!WEB.test(full)) return setError("Das ist keine gültige Adresse. Sie muss mit http://, https:// oder mailto: beginnen und darf keine Leerzeichen enthalten.");
      return onSave({ kind: "url", id: null, url: full });
    }
    if (picked === null) return setError(`Bitte wähle ${kind === "note" ? "eine Notiz" : kind === "doc" ? "eine Seite" : "einen Ordner"} aus der Liste.`);
    onSave({ kind, id: picked, url: "" });
  };

  const empty = kind === "note" ? "Es gibt noch keine Notizen." : kind === "doc" ? "Es gibt noch keine Seiten in der Dokumentation." : "Es gibt noch keine Ordner in der Dokumentation.";

  return (
    <Modal
      title="Verweis"
      width={560}
      onClose={onClose}
      footer={
        <>
          {link && (
            <SecondaryButton className="danger" onClick={() => onSave(null)}>
              Verweis entfernen
            </SecondaryButton>
          )}
          <span className="spacer" />
          <SecondaryButton onClick={onClose}>Abbrechen</SecondaryButton>
          <Button onClick={save}>Speichern</Button>
        </>
      }
    >
      <div className="field">
        <span className="field-label" id="dgl-kind-label">
          Verweis auf
        </span>
        <div className="dgl-kinds" role="radiogroup" aria-labelledby="dgl-kind-label">
          {LINK_KINDS.map((k) => {
            const Icon = LINK_ICON[k];
            return (
              <button key={k} type="button" role="radio" aria-checked={kind === k} className={`dgl-kind${kind === k ? " active" : ""}`} onClick={() => changeKind(k)}>
                <Icon size={17} />
                <span>{LINK_LABEL[k]}</span>
              </button>
            );
          })}
        </div>
        <span className="field-hint">{KIND_HINT[kind]}. Ein Klick auf das Symbol am Element öffnet sie.</span>
      </div>

      {kind === "url" ? (
        <div className="field">
          <label htmlFor="dgl-url">Adresse</label>
          <input
            id="dgl-url"
            className="field-control"
            value={url}
            autoFocus
            maxLength={2000}
            placeholder="https://beispiel.ch/seite oder name@beispiel.ch"
            onChange={(e) => {
              setUrl(e.target.value);
              setError(null);
            }}
            onKeyDown={(e) => e.key === "Enter" && save()}
          />
          <span className="field-hint">Öffnet sich im Standardbrowser, E-Mail-Adressen im Mailprogramm.</span>
        </div>
      ) : (
        <div className="field">
          <label className="input dgl-search">
            <Search size={14} />
            <input placeholder={`${LINK_LABEL[kind]} suchen …`} aria-label="Suchen" autoFocus value={query} onChange={(e) => setQuery(e.target.value)} />
          </label>
          <ul className="dgl-list" role="listbox" aria-label={LINK_LABEL[kind]}>
            {shown.map((i) => (
              <li key={i.id}>
                <button
                  type="button"
                  role="option"
                  aria-selected={picked === i.id}
                  className={`dgl-item${picked === i.id ? " active" : ""}`}
                  onClick={() => {
                    setIds((prev) => ({ ...prev, [kind]: i.id }));
                    setError(null);
                  }}
                  onDoubleClick={() => onSave({ kind, id: i.id, url: "" })}
                >
                  <span className="dgl-item-title">{i.title}</span>
                  {i.sub && <span className="dgl-item-sub">{i.sub}</span>}
                </button>
              </li>
            ))}
            {shown.length === 0 && <li className="dgl-empty muted">{items.length === 0 ? empty : "Nichts gefunden."}</li>}
          </ul>
        </div>
      )}

      {error && <p className="field-error">{error}</p>}
    </Modal>
  );
}
