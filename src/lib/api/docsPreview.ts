import { blocksToHtml, blocksToPlain, type DocBlock, type DocNodeSpec, type EditLine, type EditOp } from "../docBlocks";
import { MAX_DEPTH, buildTree, descendantIds, subtreeHeight, type DocInput, type DocKind, type DocLayout, type DocNode, type DocPage } from "../docs";

// Browser-Preview ohne Tauri: dieselben Regeln wie im Backend, aber nur im Speicher.

let pages: DocPage[] = [];
let nextId = 1;
const utcNow = () => new Date().toISOString().slice(0, 19).replace("T", " ");

const find = (id: number) => {
  const page = pages.find((p) => p.id === id);
  if (!page) throw "Seite nicht gefunden.";
  return page;
};

/** Der nächste Ordner ab `start` aufwärts (einschließlich), der nicht synchronisiert wird. */
const localAncestor = (start: number | null): number | null => {
  let current = start;
  while (current !== null) {
    const p = find(current);
    if (p.localOnly) return p.id;
    current = p.parentId;
  }
  return null;
};

/** Wie im Backend: ein Eintrag unter einem lokalen Ordner ist selbst lokal. */
const view = (p: DocPage): DocPage => {
  const from = p.localOnly ? null : localAncestor(p.parentId);
  return { ...p, localEffective: p.localOnly || from !== null, localFrom: from };
};

/** Anzahl lokaler Seiten und Ordner (für die Abgleich-Anzeige der Vorschau). */
export const previewLocalPages = () => pages.filter((p) => view(p).localEffective).length;

const cleanTitle = (title: string) => {
  const t = title.trim();
  if (t.length > 200) throw "Der Titel darf höchstens 200 Zeichen lang sein.";
  return t;
};

const siblings = (parentId: number | null) => pages.filter((p) => p.parentId === parentId).sort((a, b) => a.position - b.position || a.id - b.id);

const renumber = (parentId: number | null) => siblings(parentId).forEach((p, i) => (p.position = i));

const depthOf = (id: number) => {
  let depth = 1;
  let current = find(id).parentId;
  while (current !== null) {
    depth++;
    current = find(current).parentId;
  }
  return depth;
};

const nodeOf = (id: number): DocNode => buildTree(pages).flatMap(function walk(n): DocNode[] {
  return n.page.id === id ? [n] : n.children.flatMap(walk);
})[0];

// Nur für den Vorschau-Assistenten: die Seite nach einem vorgeschlagenen Umbau, damit „Übernehmen“ etwas bewirkt
const stashed = new Map<number, EditLine[]>();

export const docsStore = {
  stashEdit(pageId: number, lines: EditLine[]) {
    stashed.set(pageId, lines);
  },
  /** Wie im Backend: nur, wenn sich die Seite seit dem Vorschlag nicht geändert hat. */
  async applyEdit(id: number, baseUpdatedAt: string, newTitle: string | null, _ops: EditOp[]): Promise<DocPage> {
    const page = find(id);
    if (page.updatedAt !== baseUpdatedAt) throw "Die Seite wurde seit dem Vorschlag geändert. Lass dir den Vorschlag neu machen.";
    const lines = stashed.get(id) ?? [];
    const blocks: DocBlock[] = lines.flatMap((l) => (l.kind === "same" ? (l.old?.block ? [l.old.block] : []) : l.kind === "removed" ? [] : l.new));
    Object.assign(page, { title: newTitle ?? page.title, content: blocksToHtml(blocks), plain: blocksToPlain(blocks), updatedAt: utcNow() });
    return view(page);
  },
  async list(): Promise<DocPage[]> {
    return pages.map(view);
  },
  async create(parentId: number | null, title: string, kind: DocKind, localOnly = false): Promise<DocPage> {
    if (kind !== "page" && kind !== "folder") throw "Unbekannte Art des Eintrags.";
    const clean = cleanTitle(title);
    if (parentId !== null && depthOf(parentId) >= MAX_DEPTH) throw `Seiten können höchstens ${MAX_DEPTH} Ebenen tief verschachtelt werden.`;
    if (parentId !== null) find(parentId);
    const now = utcNow();
    const page: DocPage = {
      id: nextId++,
      kind,
      parentId,
      title: clean,
      content: "",
      plain: "",
      position: siblings(parentId).length,
      favorite: false,
      layout: "normal",
      createdAt: now,
      updatedAt: now,
      localOnly,
      localEffective: localOnly,
      localFrom: null,
    };
    pages.push(page);
    return view(page);
  },
  /** Wie im Backend: ein Baum aus Ordnern und Seiten samt Inhalt. */
  async createTree(parentId: number | null, nodes: DocNodeSpec[]): Promise<number[]> {
    const make = async (parent: number | null, node: DocNodeSpec): Promise<number> => {
      const page = await docsStore.create(parent, node.title, node.type);
      if (node.type === "page" && node.blocks.length > 0) {
        await docsStore.update(page.id, { title: node.title, content: blocksToHtml(node.blocks), plain: blocksToPlain(node.blocks) });
      }
      for (const child of node.children) await make(page.id, child);
      return page.id;
    };
    const ids: number[] = [];
    for (const node of nodes) ids.push(await make(parentId, node));
    return ids;
  },
  async update(id: number, input: DocInput): Promise<DocPage> {
    const page = find(id);
    Object.assign(page, { title: cleanTitle(input.title), content: input.content, plain: input.plain, updatedAt: utcNow() });
    return view(page);
  },
  async setFavorite(id: number, favorite: boolean) {
    find(id).favorite = favorite;
  },
  /** Wie im Backend: Ordner nehmen alles darin mit; unter einem lokalen Ordner lässt es sich nicht zurücknehmen. */
  async setLocalOnly(id: number, localOnly: boolean, withChildren: boolean): Promise<number> {
    const page = find(id);
    if (!localOnly) {
      const from = localAncestor(page.parentId);
      if (from !== null) {
        const name = find(from).title.trim();
        throw `${name ? `„${name}“` : "Ein Ordner darüber"} wird nicht synchronisiert, deshalb bleibt auch dieser Eintrag auf diesem Rechner. Ändere es dort oder verschiebe den Eintrag.`;
      }
    }
    let changed = 0;
    if (page.localOnly !== localOnly) {
      page.localOnly = localOnly;
      changed++;
    }
    if (!localOnly && withChildren) {
      for (const childId of descendantIds(pages, id)) {
        const child = find(childId);
        if (child.localOnly) {
          child.localOnly = false;
          changed++;
        }
      }
    }
    return changed;
  },
  async setLayout(id: number, layout: DocLayout) {
    if (layout !== "normal" && layout !== "wide") throw "Unbekannte Breite. Erlaubt: normal oder wide.";
    find(id).layout = layout;
  },
  async move(id: number, parentId: number | null) {
    const page = find(id);
    if (page.parentId === parentId) return;
    if (parentId !== null) {
      if (parentId === id || descendantIds(pages, id).includes(parentId)) throw "Eine Seite kann nicht unter sich selbst oder ihren Unterseiten liegen.";
      if (depthOf(parentId) + subtreeHeight(nodeOf(id)) > MAX_DEPTH) throw `Seiten können höchstens ${MAX_DEPTH} Ebenen tief verschachtelt werden.`;
    }
    const old = page.parentId;
    const wasLocal = view(page).localEffective;
    page.parentId = parentId;
    page.position = siblings(parentId).length;
    renumber(old);
    if (wasLocal && !view(page).localEffective) page.localOnly = true;
  },
  async place(id: number, parentId: number | null, index: number) {
    const page = find(id);
    if (page.parentId !== parentId && parentId !== null) {
      if (parentId === id || descendantIds(pages, id).includes(parentId)) throw "Eine Seite kann nicht unter sich selbst oder ihren Unterseiten liegen.";
      if (depthOf(parentId) + subtreeHeight(nodeOf(id)) > MAX_DEPTH) throw `Seiten können höchstens ${MAX_DEPTH} Ebenen tief verschachtelt werden.`;
    }
    const old = page.parentId;
    const wasLocal = view(page).localEffective;
    const list = siblings(parentId).filter((p) => p.id !== id);
    list.splice(Math.min(Math.max(index, 0), list.length), 0, page);
    page.parentId = parentId;
    list.forEach((p, i) => (p.position = i));
    if (old !== parentId) {
      renumber(old);
      if (wasLocal && !view(page).localEffective) page.localOnly = true;
    }
  },
  async shift(id: number, delta: number) {
    const page = find(id);
    const list = siblings(page.parentId);
    const index = list.findIndex((p) => p.id === id);
    const target = index + Math.sign(delta);
    if (target < 0 || target >= list.length) return;
    [list[index], list[target]] = [list[target], list[index]];
    list.forEach((p, i) => (p.position = i));
  },
  async remove(id: number): Promise<number> {
    const page = find(id);
    const doomed = new Set([id, ...descendantIds(pages, id)]);
    pages = pages.filter((p) => !doomed.has(p.id));
    renumber(page.parentId);
    return doomed.size;
  },
};
