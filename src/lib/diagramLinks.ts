import { useCallback, useMemo } from "react";
import { ExternalLink, FileText, Folder, NotebookText, type LucideIcon } from "lucide-react";
import { openExternal } from "./api/links";
import { requestOpenDoc } from "./docsNav";
import { pageTitle, type DocPage } from "./docs";
import type { DiagramLink, LinkKind } from "./diagrams";
import { useNavigate } from "./navigation";
import { requestOpenNote } from "./notesNav";
import { noteTitle } from "./notes";
import { useDocs } from "./useDocs";
import { useNotes } from "./useNotes";

export const LINK_LABEL: Record<LinkKind, string> = { note: "Notiz", doc: "Doku-Seite", folder: "Doku-Ordner", url: "Link" };

export const LINK_ICON: Record<LinkKind, LucideIcon> = { note: NotebookText, doc: FileText, folder: Folder, url: ExternalLink };

export const LINK_KINDS: LinkKind[] = ["note", "doc", "folder", "url"];

export interface ResolvedLink {
  /** Name des Ziels, bei einer Adresse die Adresse ohne „https://“ */
  title: string;
  /** Das Ziel gibt es nicht mehr */
  broken: boolean;
}

/** Ordner und Seiten über dem Eintrag, für die Anzeige „Netzwerk / Switches“. */
export function docPath(page: DocPage, byId: Map<number, DocPage>): string {
  const parts: string[] = [];
  const seen = new Set<number>([page.id]);
  for (let p = page.parentId === null ? undefined : byId.get(page.parentId); p && !seen.has(p.id); p = p.parentId === null ? undefined : byId.get(p.parentId)) {
    seen.add(p.id);
    parts.unshift(pageTitle(p));
  }
  return parts.join(" / ");
}

/** Die Adresse zum Anzeigen: ohne Schema, ohne Pfad-Anhängsel am Ende. */
export const shortUrl = (url: string) => url.replace(/^(https?:\/\/|mailto:)/i, "").replace(/\/$/, "");

/** Macht aus einer Eingabe eine vollständige Adresse: „example.com“ wird zu „https://example.com“, „a@b.ch“ zu „mailto:a@b.ch“. */
export function normalizeUrl(input: string): string {
  const text = input.trim();
  if (!text || /^[a-z][a-z0-9+.-]*:/i.test(text)) return text;
  if (/^[^\s@/]+@[^\s@/]+\.[^\s@/]+$/.test(text)) return `mailto:${text}`;
  return `https://${text}`;
}

/** Auflösen und Öffnen von Verweisen. Eine Stelle, die Notizen und die Dokumentation einmal lädt. */
export function useLinks() {
  const navigate = useNavigate();
  const { notes } = useNotes();
  const { pages } = useDocs();
  const noteById = useMemo(() => new Map(notes.map((n) => [n.id, n])), [notes]);
  const pageById = useMemo(() => new Map(pages.map((p) => [p.id, p])), [pages]);

  const resolve = useCallback(
    (link: DiagramLink): ResolvedLink => {
      if (link.kind === "url") return { title: shortUrl(link.url), broken: false };
      if (link.kind === "note") {
        const n = link.id === null ? undefined : noteById.get(link.id);
        return n ? { title: noteTitle(n), broken: false } : { title: "Notiz nicht mehr vorhanden", broken: true };
      }
      const p = link.id === null ? undefined : pageById.get(link.id);
      const fitting = p && (link.kind === "folder") === (p.kind === "folder") ? p : undefined;
      return fitting ? { title: pageTitle(fitting), broken: false } : { title: link.kind === "folder" ? "Ordner nicht mehr vorhanden" : "Seite nicht mehr vorhanden", broken: true };
    },
    [noteById, pageById],
  );

  /** Öffnet das Ziel: Notizen und Dokumentation in der App, Adressen im Standardprogramm. Meldet einen Fehler als Text. */
  const open = useCallback(
    async (link: DiagramLink): Promise<string | null> => {
      if (resolve(link).broken) return "Das Ziel dieses Verweises gibt es nicht mehr.";
      try {
        if (link.kind === "url") await openExternal(link.url);
        else if (link.kind === "note" && link.id !== null) {
          requestOpenNote(link.id);
          navigate("notes");
        } else if (link.id !== null) {
          requestOpenDoc(link.id);
          navigate("docs");
        }
        return null;
      } catch (e) {
        return String(e);
      }
    },
    [resolve, navigate],
  );

  return { notes, pages, resolve, open };
}

export type DiagramLinks = ReturnType<typeof useLinks>;
