import { useEffect, useRef, useState } from "react";
import {
  CheckSquare,
  Download,
  FileText,
  FolderOpen,
  HardDriveDownload,
  Moon,
  NotebookText,
  PanelLeftClose,
  PanelLeftOpen,
  Plus,
  Sun,
  Unlink,
  Upload,
  type LucideIcon,
} from "lucide-react";
import { TitleBar } from "./TitleBar";
import { Button } from "../components/ui/Button";
import { SecondaryButton } from "../components/ui/SecondaryButton";
import { ContextMenu, type ContextMenuItem } from "../components/ui/ContextMenu";
import { Logo } from "../components/ui/Logo";
import { NotesView } from "../views/NotesView";
import { TasksView } from "../views/TasksView";
import { DialogsProvider, useDialogs } from "../lib/dialogs";
import { useAppTheme } from "../lib/appTheme";
import { createAndOpenNote } from "../lib/notesActions";
import { bucketAccent } from "../lib/tasks";
import { useTasks } from "../lib/useTasks";
import {
  createFile,
  disconnect,
  downloadCopy,
  importCopy,
  openFile,
  reconnect,
  retrySave,
  startBrowserOnly,
  useFileStore,
  type StoreState,
} from "./fileStore";
import "../components/layout/Sidebar.css";
import "../components/layout/TitleBar.css";
import "./aufgaben.css";

type View = "tasks" | "notes";

const NAV: { id: View; label: string; icon: LucideIcon }[] = [
  { id: "tasks", label: "Aufgaben", icon: CheckSquare },
  { id: "notes", label: "Notizen", icon: NotebookText },
];

const SIDEBAR_KEY = "sidebarCollapsed";
const VIEW_KEY = "wz-aufgaben:view";

/** Bereich, der zuletzt offen war. */
function readView(): View {
  try {
    return localStorage.getItem(VIEW_KEY) === "notes" ? "notes" : "tasks";
  } catch {
    return "tasks";
  }
}

const stateText = (s: StoreState) => (s.save === "saving" ? "Speichert …" : s.save === "error" ? "Nicht gespeichert" : "Gespeichert");

const clock = (ms: number | null) => (ms === null ? "" : new Date(ms).toLocaleTimeString("de-CH", { hour: "2-digit", minute: "2-digit" }));

/** Willkommen und Neustart: die Datei wählen, in der Aufgaben und Notizen liegen. */
function Connect({ store }: { store: StoreState }) {
  const returning = store.phase === "reconnect";
  const [busy, setBusy] = useState(false);
  const run = async (action: () => Promise<void>) => {
    setBusy(true);
    try {
      await action();
    } finally {
      setBusy(false);
    }
  };

  return (
    <main className="az-connect">
      <section className="az-connect-card card" aria-labelledby="az-connect-title">
        <Logo size={32} />
        <h1 id="az-connect-title" className="page-title">
          {returning ? "Weiter, wo du aufgehört hast" : "Aufgaben und Notizen"}
        </h1>

        {returning ? (
          <>
            <p className="muted">
              Der Browser fragt nach einem Neustart einmal nach, ob er wieder auf <strong className="az-name">{store.fileName}</strong> zugreifen darf.
            </p>
            <div className="az-connect-actions">
              <Button className="az-wide" disabled={busy} onClick={() => void run(reconnect)}>
                Zugriff erlauben
              </Button>
              <SecondaryButton className="az-wide" disabled={busy} onClick={() => void run(openFile)}>
                <FolderOpen size={16} />
                Andere Datei öffnen
              </SecondaryButton>
            </div>
          </>
        ) : store.canUseFiles ? (
          <>
            <p className="muted">
              Alles liegt in einer Datei, die du selbst wählst. Legst du sie in OneDrive ab, hast du Aufgaben und Notizen auf jedem Rechner.
            </p>
            <div className="az-connect-actions">
              <Button className="az-wide" disabled={busy} onClick={() => void run(createFile)}>
                <Plus size={16} />
                Neue Datei anlegen
              </Button>
              <SecondaryButton className="az-wide" disabled={busy} onClick={() => void run(openFile)}>
                <FolderOpen size={16} />
                Vorhandene Datei öffnen
              </SecondaryButton>
            </div>
          </>
        ) : (
          <p className="muted">
            Dieser Browser kann keine Dateien direkt speichern. Aufgaben und Notizen bleiben in diesem Browser, und über das Menü oben rechts lassen sie
            sich als Datei sichern. Mit Edge oder Chrome geht auch die Datei in OneDrive.
          </p>
        )}

        {store.error && (
          <p className="field-error" role="alert">
            {store.error}
          </p>
        )}

        <button type="button" className="az-link" onClick={() => startBrowserOnly()}>
          {returning ? "Ohne Datei weiterarbeiten" : "Nur in diesem Browser speichern"}
        </button>
      </section>
    </main>
  );
}

function Sidebar({ view, onView, collapsed, store }: { view: View; onView: (v: View) => void; collapsed: boolean; store: StoreState }) {
  const { tasks, buckets } = useTasks();
  const { openNewTask, openNewBucket, openBucketMenu, openBoardMenu } = useDialogs();
  const { theme, setTheme } = useAppTheme();
  const openCount = tasks.filter((t) => !t.done).length;

  return (
    <aside className={`sidebar${collapsed ? " collapsed" : ""}`} aria-hidden={collapsed} inert={collapsed}>
      <div className="sidebar-inner">
        <div className="sidebar-actions">
          <Button className="sidebar-action-btn" onClick={() => openNewTask()}>
            <Plus size={16} />
            Neue Aufgabe
          </Button>
          <SecondaryButton className="sidebar-action-btn" onClick={() => void createAndOpenNote(() => onView("notes"))}>
            <Plus size={16} />
            Neue Notiz
          </SecondaryButton>
        </div>

        <nav className="sidebar-nav">
          {NAV.map(({ id, label, icon: Icon }) => (
            <button key={id} type="button" className={`sidebar-link${view === id ? " active" : ""}`} onClick={() => onView(id)}>
              <Icon size={17} strokeWidth={1.75} />
              <span className="sidebar-link-label">{label}</span>
              {id === "tasks" && openCount > 0 && <span className="sidebar-badge">{openCount}</span>}
            </button>
          ))}
        </nav>

        <div className="sidebar-section">
          <div className="sidebar-section-head">
            <span>Buckets</span>
            <button type="button" className="icon-btn" aria-label="Bucket hinzufügen" onClick={openNewBucket}>
              <Plus size={14} />
            </button>
          </div>
          <div
            className="sidebar-list"
            onContextMenu={(e) => {
              e.preventDefault();
              if (e.target === e.currentTarget || (e.target as Element).closest(".sidebar-empty")) openBoardMenu(e.clientX, e.clientY);
            }}
          >
            {buckets.length === 0 && <p className="sidebar-empty">Noch keine Buckets</p>}
            {buckets.map((b) => (
              <button
                key={b.id}
                type="button"
                className="sidebar-link small"
                onClick={() => onView("tasks")}
                onContextMenu={(e) => {
                  e.preventDefault();
                  openBucketMenu(b, e.clientX, e.clientY);
                }}
              >
                <span className={`sidebar-dot${b.color ? " colored" : ""}`} style={b.color ? { backgroundColor: bucketAccent(b) } : undefined} aria-hidden />
                <span className="sidebar-link-label">{b.name}</span>
                <span className="sidebar-count">{tasks.filter((t) => t.bucketId === b.id && !t.done).length}</span>
              </button>
            ))}
          </div>
        </div>

        <div className="sidebar-footer">
          <div className="sidebar-user">
            <span className="avatar">
              <FileText size={14} />
            </span>
            <div className="sidebar-user-text">
              <span className="sidebar-user-name">{store.fileName ?? "Dieser Browser"}</span>
              <span className="sidebar-user-sub">{store.save === "saved" && store.savedAt ? `Gespeichert um ${clock(store.savedAt)}` : stateText(store)}</span>
            </div>
          </div>
          <div className="sidebar-footer-actions">
            <button
              type="button"
              className="icon-btn"
              aria-label={theme === "dark" ? "Helles Design" : "Dunkles Design"}
              title={theme === "dark" ? "Helles Design" : "Dunkles Design"}
              onClick={() => setTheme(theme === "dark" ? "light" : "dark")}
            >
              {theme === "dark" ? <Sun size={16} /> : <Moon size={16} />}
            </button>
          </div>
        </div>
      </div>
    </aside>
  );
}

function Workspace({ store }: { store: StoreState }) {
  const [view, setViewState] = useState<View>(readView);
  const [collapsed, setCollapsed] = useState(() => {
    try {
      const saved = localStorage.getItem(SIDEBAR_KEY);
      return saved === null ? window.innerWidth < 860 : saved === "1";
    } catch {
      return false;
    }
  });
  const [menu, setMenu] = useState<{ x: number; y: number } | null>(null);
  const picker = useRef<HTMLInputElement>(null);

  const setView = (next: View) => {
    setViewState(next);
    try {
      localStorage.setItem(VIEW_KEY, next);
    } catch {
      /* Merken ist nur Komfort */
    }
  };

  useEffect(() => {
    try {
      localStorage.setItem(SIDEBAR_KEY, collapsed ? "1" : "0");
    } catch {
      /* Merken ist nur Komfort */
    }
  }, [collapsed]);

  // Strg+B blendet die Seitenleiste ein oder aus, wie in der App
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "b") {
        e.preventDefault();
        setCollapsed((c) => !c);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const items: ContextMenuItem[] = [];
  if (store.canUseFiles) {
    if (store.mode === "file") {
      items.push(
        { label: "Andere Datei öffnen …", icon: FolderOpen, onClick: () => void openFile() },
        { label: "Als neue Datei speichern …", icon: HardDriveDownload, onClick: () => void createFile() },
      );
    } else {
      items.push(
        { label: "In Datei speichern …", icon: HardDriveDownload, onClick: () => void createFile() },
        { label: "Datei öffnen …", icon: FolderOpen, onClick: () => void openFile() },
      );
    }
  } else {
    items.push({ label: "Aus Datei importieren …", icon: Upload, onClick: () => picker.current?.click() });
  }
  items.push({ label: "Kopie herunterladen", icon: Download, divider: true, onClick: downloadCopy });
  if (store.mode === "file") items.push({ label: "Datei lösen", icon: Unlink, onClick: disconnect });

  const Current = view === "notes" ? NotesView : TasksView;

  return (
    <div className="app-shell">
      <TitleBar
        left={
          <button
            type="button"
            className="icon-btn titlebar-toggle"
            aria-label={collapsed ? "Seitenleiste einblenden" : "Seitenleiste ausblenden"}
            title={`${collapsed ? "Seitenleiste einblenden" : "Seitenleiste ausblenden"} (Strg B)`}
            onClick={() => setCollapsed((c) => !c)}
          >
            {collapsed ? <PanelLeftOpen size={16} /> : <PanelLeftClose size={16} />}
          </button>
        }
        right={
          <button
            type="button"
            className="az-file"
            aria-haspopup="menu"
            title={store.mode === "file" ? `Datei: ${store.fileName}` : "Gespeichert wird nur in diesem Browser"}
            onClick={(e) => {
              const r = e.currentTarget.getBoundingClientRect();
              setMenu({ x: r.right - 220, y: r.bottom + 4 });
            }}
          >
            <span className={`az-dot ${store.save}`} aria-hidden />
            <span className="az-file-name">{store.fileName ?? "Nur im Browser"}</span>
            <span className="az-file-state">{stateText(store)}</span>
          </button>
        }
      />
      <div className="app-body">
        <Sidebar view={view} onView={setView} collapsed={collapsed} store={store} />
        <main className="app-content">
          <Current />
        </main>

        {store.save === "error" && (
          <div className="az-banner" role="alert">
            <span>{store.error ?? "Speichern ist fehlgeschlagen."}</span>
            <SecondaryButton className="sm" onClick={() => void retrySave()}>
              Erneut versuchen
            </SecondaryButton>
          </div>
        )}
      </div>

      {menu && <ContextMenu x={menu.x} y={menu.y} items={items} onClose={() => setMenu(null)} />}
      <input
        ref={picker}
        type="file"
        accept="application/json,.json"
        hidden
        onChange={(e) => {
          const file = e.target.files?.[0];
          e.target.value = "";
          if (file) void importCopy(file);
        }}
      />
    </div>
  );
}

/** Die ganze Seite: je nach Stand der Verbindung zur Datei der Willkommens-Bildschirm oder die Arbeitsfläche. */
export function Shell() {
  const store = useFileStore();

  if (store.phase === "loading") {
    return (
      <div className="app-shell">
        <TitleBar />
      </div>
    );
  }

  if (store.phase !== "ready") {
    return (
      <div className="app-shell">
        <TitleBar />
        <Connect store={store} />
      </div>
    );
  }

  return (
    <DialogsProvider>
      <Workspace store={store} />
    </DialogsProvider>
  );
}
