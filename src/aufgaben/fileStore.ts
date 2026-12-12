/**
 * Speicher der eigenständigen Seite für Aufgaben und Notizen.
 *
 * Aufgaben und Notizen liegen in einer JSON-Datei, die man selbst wählt (am besten in OneDrive, dann hat man sie auf jedem
 * Rechner). Der Browser darf dorthin schreiben, sobald man die Datei einmal ausgewählt hat (File System Access API,
 * Edge und Chrome). Zusätzlich liegt immer eine Kopie im Browserspeicher, damit nichts verloren geht, falls die Datei
 * einmal nicht erreichbar ist. Ohne Dateizugriff (z. B. Firefox) bleibt der Browserspeicher samt Export und Import.
 */
import { useSyncExternalStore } from "react";
import { workspaceRestore, workspaceSnapshot } from "../lib/api/browserStore";
import { notifyChange, onChange } from "../lib/changes";

const APP_ID = "wissenszentrum-aufgaben";
const FORMAT = 1;
const BACKUP_KEY = "wz-aufgaben:backup";
const MODE_KEY = "wz-aufgaben:mode";
const DB_NAME = "wz-aufgaben";
const DB_STORE = "kv";
const HANDLE_KEY = "file";
const SAVE_DELAY_MS = 350;
const DEFAULT_NAME = "Aufgaben und Notizen.json";

// --- Browser-Schnittstellen, die TypeScript noch nicht kennt ----------------

interface Writable {
  write(data: string): Promise<void>;
  close(): Promise<void>;
}

interface FsHandle {
  kind: "file";
  name: string;
  getFile(): Promise<File>;
  createWritable(): Promise<Writable>;
  queryPermission?(options: { mode: "readwrite" }): Promise<PermissionState>;
  requestPermission?(options: { mode: "readwrite" }): Promise<PermissionState>;
}

interface PickerOptions {
  suggestedName?: string;
  types?: { description: string; accept: Record<string, string[]> }[];
  multiple?: boolean;
}

interface FsWindow {
  showSaveFilePicker?: (options?: PickerOptions) => Promise<FsHandle>;
  showOpenFilePicker?: (options?: PickerOptions) => Promise<FsHandle[]>;
}

const fsWindow = window as unknown as FsWindow;
const FILE_TYPES: PickerOptions["types"] = [{ description: "Aufgaben und Notizen (JSON)", accept: { "application/json": [".json"] } }];

// --- Zustand für die Oberfläche ---------------------------------------------

export type Phase = "loading" | "choose" | "reconnect" | "ready";
export type SaveState = "saved" | "saving" | "error";

export interface StoreState {
  phase: Phase;
  /** Wohin gespeichert wird: in die gewählte Datei oder nur in den Browser */
  mode: "file" | "browser";
  fileName: string | null;
  save: SaveState;
  /** Meldung zu Fehlern beim Laden oder Speichern */
  error: string | null;
  /** Kann dieser Browser Dateien direkt öffnen und speichern? */
  canUseFiles: boolean;
  savedAt: number | null;
}

let state: StoreState = {
  phase: "loading",
  mode: "browser",
  fileName: null,
  save: "saved",
  error: null,
  canUseFiles: typeof fsWindow.showSaveFilePicker === "function" && typeof fsWindow.showOpenFilePicker === "function",
  savedAt: null,
};

const listeners = new Set<() => void>();

function set(patch: Partial<StoreState>) {
  state = { ...state, ...patch };
  listeners.forEach((l) => l());
}

const subscribe = (l: () => void) => {
  listeners.add(l);
  return () => listeners.delete(l);
};

export const useFileStore = (): StoreState => useSyncExternalStore(subscribe, () => state);

// --- Kleine Hilfen ------------------------------------------------------------

const isAbort = (e: unknown) => e instanceof DOMException && e.name === "AbortError";

const message = (e: unknown, fallback: string) => {
  if (typeof e === "string") return e;
  if (e instanceof DOMException && e.name === "NotAllowedError") return "Der Browser darf nicht mehr auf die Datei zugreifen.";
  if (e instanceof Error && e.message) return e.message;
  return fallback;
};

function readLocal(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

function writeLocal(key: string, value: string) {
  try {
    localStorage.setItem(key, value);
  } catch {
    /* Die Kopie im Browser ist nur eine Sicherheit */
  }
}

// Das Datei-Handle merkt sich der Browser in IndexedDB, damit man die Datei beim nächsten Start nicht erneut wählen muss
function openDb(): Promise<IDBDatabase> {
  return new Promise((resolve, reject) => {
    const req = indexedDB.open(DB_NAME, 1);
    req.onupgradeneeded = () => req.result.createObjectStore(DB_STORE);
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => reject(req.error);
  });
}

async function idb<T>(run: (store: IDBObjectStore) => IDBRequest<T>, write = false): Promise<T | undefined> {
  try {
    const db = await openDb();
    return await new Promise<T>((resolve, reject) => {
      const req = run(db.transaction(DB_STORE, write ? "readwrite" : "readonly").objectStore(DB_STORE));
      req.onsuccess = () => resolve(req.result);
      req.onerror = () => reject(req.error);
    });
  } catch {
    return undefined;
  }
}

const loadHandle = () => idb<FsHandle>((s) => s.get(HANDLE_KEY) as IDBRequest<FsHandle>);
const storeHandle = (h: FsHandle) => idb((s) => s.put(h, HANDLE_KEY), true);
const forgetHandle = () => idb((s) => s.delete(HANDLE_KEY), true);

// --- Daten lesen und schreiben ---------------------------------------------------

const serialize = () => JSON.stringify({ app: APP_ID, format: FORMAT, savedAt: new Date().toISOString(), ...workspaceSnapshot() }, null, 2);

/** Der Inhalt ohne Zeitstempel, um zwei Stände zu vergleichen. */
const fingerprint = () => JSON.stringify(workspaceSnapshot());

/** Setzt den Stand aus dem Text einer Datei. Eine leere Datei ist ein leerer Stand. */
function apply(text: string) {
  if (!text.trim()) return workspaceRestore({ buckets: [], tasks: [] });
  let data: unknown;
  try {
    data = JSON.parse(text);
  } catch {
    throw "Die Datei ist keine gültige Aufgaben-Datei.";
  }
  workspaceRestore(data);
}

/** Löst nach dem Laden eine Anzeige-Aktualisierung aus, ohne dass daraus wieder ein Speichern wird. */
let suppressSave = false;
function announceLoaded() {
  suppressSave = true;
  try {
    notifyChange("tasks");
    notifyChange("notes");
  } finally {
    suppressSave = false;
  }
}

let handle: FsHandle | null = null;
let knownModified = 0;
let timer: number | undefined;
let queue: Promise<void> = Promise.resolve();

async function ensureWritable(h: FsHandle): Promise<boolean> {
  if (!h.queryPermission) return true;
  if ((await h.queryPermission({ mode: "readwrite" })) === "granted") return true;
  return (await h.requestPermission?.({ mode: "readwrite" })) === "granted";
}

async function readHandle(h: FsHandle): Promise<string> {
  const file = await h.getFile();
  knownModified = file.lastModified;
  return file.text();
}

async function writeNow(): Promise<void> {
  const text = serialize();
  writeLocal(BACKUP_KEY, text);
  if (state.mode !== "file" || !handle) return set({ save: "saved", error: null, savedAt: Date.now() });
  set({ save: "saving" });
  try {
    const out = await handle.createWritable();
    await out.write(text);
    await out.close();
    knownModified = (await handle.getFile()).lastModified;
    set({ save: "saved", error: null, savedAt: Date.now() });
  } catch (e) {
    set({ save: "error", error: message(e, "Speichern in die Datei ist fehlgeschlagen.") });
  }
}

/** Schreibt nacheinander, nie zwei Schreibvorgänge gleichzeitig. */
function persist(): Promise<void> {
  window.clearTimeout(timer);
  timer = undefined;
  queue = queue.then(writeNow);
  return queue;
}

function scheduleSave() {
  if (state.phase !== "ready" || suppressSave) return;
  set({ save: "saving" });
  window.clearTimeout(timer);
  timer = window.setTimeout(() => void persist(), SAVE_DELAY_MS);
}

// --- Verbinden --------------------------------------------------------------

async function connect(h: FsHandle, how: "load" | "write") {
  if (!(await ensureWritable(h))) throw "Ohne Schreibzugriff kann die Datei nicht verwendet werden.";
  if (how === "load") apply(await readHandle(h));
  handle = h;
  await storeHandle(h);
  writeLocal(MODE_KEY, "file");
  set({ phase: "ready", mode: "file", fileName: h.name, error: null, save: "saved" });
  if (how === "write") await persist();
  else writeLocal(BACKUP_KEY, serialize());
  announceLoaded();
}

/** Beim Start: gemerkte Datei laden, sonst die Kopie im Browser, sonst den Auswahl-Bildschirm zeigen. */
export async function boot(): Promise<void> {
  onChange("tasks", scheduleSave);
  onChange("notes", scheduleSave);
  window.addEventListener("focus", () => void checkForOutsideChanges());
  document.addEventListener("visibilitychange", () => {
    if (document.visibilityState === "hidden" && timer !== undefined) void persist();
    else void checkForOutsideChanges();
  });
  window.addEventListener("beforeunload", (e) => {
    if (timer !== undefined || state.save === "saving" || state.save === "error") e.preventDefault();
  });

  const remembered = state.canUseFiles ? await loadHandle() : undefined;
  if (remembered) {
    try {
      if ((await remembered.queryPermission?.({ mode: "readwrite" })) === "granted") return await connect(remembered, "load");
      handle = remembered;
      return set({ phase: "reconnect", fileName: remembered.name });
    } catch (e) {
      handle = null;
      set({ error: message(e, "Die gewählte Datei konnte nicht geöffnet werden.") });
    }
  }

  const backup = readLocal(BACKUP_KEY);
  if (readLocal(MODE_KEY) === "browser" && backup) {
    try {
      apply(backup);
      set({ phase: "ready", mode: "browser", fileName: null });
      return announceLoaded();
    } catch {
      /* Beschädigte Kopie: lieber neu entscheiden lassen */
    }
  }
  set({ phase: "choose" });
}

/** Nach einem Neustart fragt der Browser einmal erneut nach dem Zugriff; das geht nur auf einen Klick hin. */
export async function reconnect(): Promise<void> {
  if (!handle) return set({ phase: "choose" });
  try {
    await connect(handle, "load");
  } catch (e) {
    set({ error: message(e, "Die Datei konnte nicht geöffnet werden.") });
  }
}

/** Neue, leere Datei anlegen. Hat man schon Aufgaben im Browser, wandern sie in die neue Datei. */
export async function createFile(): Promise<void> {
  try {
    const h = await fsWindow.showSaveFilePicker!({ suggestedName: DEFAULT_NAME, types: FILE_TYPES });
    if (state.phase === "choose") workspaceRestore({ buckets: [], tasks: [] });
    await connect(h, "write");
  } catch (e) {
    if (!isAbort(e)) set({ error: message(e, "Die Datei konnte nicht angelegt werden.") });
  }
}

/** Vorhandene Datei öffnen, auch eine Ausgabe aus dem Wissenszentrum. */
export async function openFile(): Promise<void> {
  try {
    const [h] = await fsWindow.showOpenFilePicker!({ types: FILE_TYPES, multiple: false });
    if (!h) return;
    await connect(h, "load");
  } catch (e) {
    if (!isAbort(e)) set({ error: message(e, "Die Datei konnte nicht geöffnet werden.") });
  }
}

/** Ohne Datei arbeiten: gespeichert wird nur im Browser dieses Rechners. */
export function startBrowserOnly(): void {
  const backup = readLocal(BACKUP_KEY);
  try {
    apply(backup ?? "");
  } catch {
    workspaceRestore({ buckets: [], tasks: [] });
  }
  handle = null;
  void forgetHandle();
  writeLocal(MODE_KEY, "browser");
  set({ phase: "ready", mode: "browser", fileName: null, error: null, save: "saved" });
  announceLoaded();
}

/** Löst die Datei, die Aufgaben bleiben im Browser erhalten. */
export function disconnect(): void {
  startBrowserOnly();
}

/** Nach einem Fehler beim Speichern: Zugriff erneut erlauben und noch einmal schreiben. */
export async function retrySave(): Promise<void> {
  if (handle && !(await ensureWritable(handle).catch(() => false))) {
    return set({ save: "error", error: "Der Zugriff auf die Datei wurde nicht erlaubt." });
  }
  await persist();
}

/** Lädt die Aufgaben als Datei herunter, für Browser ohne Dateizugriff oder als Sicherung. */
export function downloadCopy(): void {
  const url = URL.createObjectURL(new Blob([serialize()], { type: "application/json" }));
  const a = document.createElement("a");
  a.href = url;
  a.download = DEFAULT_NAME;
  a.click();
  window.setTimeout(() => URL.revokeObjectURL(url), 10_000);
}

/** Importiert eine ausgewählte Datei in den aktuellen Speicher (für Browser ohne Dateizugriff). */
export async function importCopy(file: File): Promise<void> {
  try {
    apply(await file.text());
    if (state.mode === "browser") writeLocal(MODE_KEY, "browser");
    set({ phase: "ready", error: null });
    announceLoaded();
    await persist();
  } catch (e) {
    set({ error: message(e, "Die Datei konnte nicht gelesen werden.") });
  }
}

/** Wurde die Datei von einem anderen Rechner geändert (OneDrive), wird sie beim Zurückkehren ins Fenster neu geladen. */
async function checkForOutsideChanges(): Promise<void> {
  if (state.phase !== "ready" || state.mode !== "file" || !handle) return;
  if (timer !== undefined || state.save === "saving") return;
  try {
    const file = await handle.getFile();
    if (file.lastModified === knownModified) return;
    const text = await file.text();
    knownModified = file.lastModified;
    // Eigene Schreibvorgänge ändern nur den Zeitstempel: nur bei anderem Inhalt neu laden
    const before = fingerprint();
    apply(text);
    if (fingerprint() !== before) announceLoaded();
    set({ error: null });
  } catch {
    /* Datei gerade gesperrt oder nicht erreichbar: beim nächsten Zurückkehren erneut versuchen */
  }
}
