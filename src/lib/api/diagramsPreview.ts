import type { Diagram, DiagramDoc } from "../diagrams";

// Browser-Preview ohne Tauri: dieselben Grundregeln wie im Backend, aber nur im Speicher.

let diagrams: Diagram[] = [];
let nextId = 1;
const utcNow = () => new Date().toISOString().slice(0, 19).replace("T", " ");

const find = (id: number) => {
  const d = diagrams.find((x) => x.id === id);
  if (!d) throw "Diagramm nicht gefunden.";
  return d;
};

const cleanTitle = (title: string) => {
  const t = title.trim();
  if (!t) throw "Bitte gib einen Namen ein.";
  if (t.length > 120) throw "Der Name darf höchstens 120 Zeichen lang sein.";
  return t;
};

const copyDoc = (doc: DiagramDoc): DiagramDoc => ({ nodes: doc.nodes.map((n) => ({ ...n })), edges: doc.edges.map((e) => ({ ...e })) });

/** Mindestprüfung: Verbindungen brauchen Elemente, Kennungen sind eindeutig. */
function check(doc: DiagramDoc) {
  const ids = new Set<string>();
  for (const n of doc.nodes) {
    if (!n.id || ids.has(n.id)) throw "Zwei Elemente haben dieselbe Kennung.";
    ids.add(n.id);
  }
  const pairs = new Set<string>();
  for (const e of doc.edges) {
    if (!ids.has(e.from) || !ids.has(e.to)) throw "Eine Verbindung führt zu einem Element, das es nicht gibt.";
    if (e.from === e.to) throw "Ein Element kann nicht mit sich selbst verbunden werden.";
    if (pairs.has(`${e.from}>${e.to}`)) throw "Diese Verbindung gibt es bereits.";
    pairs.add(`${e.from}>${e.to}`);
  }
}

/** Anzahl lokaler Diagramme (für die Abgleich-Anzeige der Vorschau). */
export const previewLocalDiagrams = () => diagrams.filter((d) => d.localOnly).length;

export const diagramsStore = {
  async list(): Promise<Diagram[]> {
    return [...diagrams].sort((a, b) => b.updatedAt.localeCompare(a.updatedAt) || b.id - a.id).map((d) => ({ ...d, ...copyDoc(d) }));
  },
  async create(title: string, localOnly = false) {
    const id = nextId++;
    diagrams.push({ id, title: cleanTitle(title), updatedAt: utcNow(), nodes: [], edges: [], localOnly });
    return id;
  },
  async setLocalOnly(id: number, localOnly: boolean) {
    find(id).localOnly = localOnly;
  },
  async rename(id: number, title: string) {
    const d = find(id);
    d.title = cleanTitle(title);
    d.updatedAt = utcNow();
  },
  async remove(id: number) {
    find(id);
    diagrams = diagrams.filter((d) => d.id !== id);
  },
  async duplicate(id: number) {
    const d = find(id);
    const copy = nextId++;
    diagrams.push({ ...d, ...copyDoc(d), id: copy, title: `${d.title.slice(0, 111)} (Kopie)`, updatedAt: utcNow() });
    return copy;
  },
  async save(id: number, doc: DiagramDoc) {
    const d = find(id);
    check(doc);
    Object.assign(d, copyDoc(doc));
    d.updatedAt = utcNow();
    return d.updatedAt;
  },
};
