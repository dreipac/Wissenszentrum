import { Channel, invoke } from "@tauri-apps/api/core";
import { formatLongDay, toDateTimeStr } from "../dates";
import type { DocNodeSpec, DocStats, EditLine, EditOp, EditStats } from "../docBlocks";
import { previewAnswer, previewPlanned } from "./assistantPreview";
import { inTauri } from "./runtime";

/** Wählbare Betriebsarten. „Auto“ entscheidet pro Nachricht; die Kennungen der Modelle stehen auch im Backend. */
export const ASSISTANT_MODELS = [
  {
    id: "auto",
    label: "Auto",
    hint: "Empfohlen. Haiku beantwortet einfache Fragen schnell, Sonnet übernimmt Aufträge wie Lösen, Schreiben und Seiten aufbauen. Kommt Haiku mit den Werkzeugen nicht zurecht, wiederholt die App die Frage selbst mit Sonnet.",
  },
  { id: "claude-haiku-5-5", label: "Haiku 5.5", hint: "Immer das schnellste Modell. Es verbraucht am wenigsten von deinem Nutzungskontingent und reicht für die meisten Fragen." },
  { id: "claude-sonnet-5-5", label: "Sonnet 5.5", hint: "Immer Sonnet: genauer bei langen Seiten und Zusammenhängen, braucht dafür mehr von deinem Nutzungskontingent." },
] as const;

export const DEFAULT_ASSISTANT_MODEL: string = ASSISTANT_MODELS[0].id;

export const modelLabel = (id: string) => ASSISTANT_MODELS.find((m) => m.id === id)?.label ?? id;

export interface AssistantStatus {
  model: string;
  /** Claude Code ist auf diesem Rechner gefunden worden */
  available: boolean;
  /** Wo es liegt (leer, wenn nicht gefunden) */
  cliPath: string;
  /** Der Pfad aus den Einstellungen (leer = automatisch suchen) */
  configuredPath: string;
}

/** Ergebnis der Prüfung von Claude Code mit einer kleinen Probefrage. */
export interface AssistantCheck {
  version: string;
  answer: string;
}

export interface AssistantSource {
  kind: "doc" | "note";
  id: number;
  title: string;
}

/**
 * Etwas, das der Assistent gelesen hat, mit dem Stand beim Lesen (`stamp` = „zuletzt geändert“). Bei der nächsten Frage
 * vergleicht das Backend den Stand mit den Daten: Was gleich ist, muss er nicht neu lesen.
 */
export interface ReadItem {
  kind: "doc" | "note" | "task" | "event";
  id: number;
  title: string;
  stamp: string;
  excerpt: string;
  truncated: boolean;
}

/** Termin, den der Assistent vorschlägt. Eingetragen wird er erst nach Bestätigung durch die Person. */
export interface EventProposal {
  title: string;
  description: string;
  location: string;
  /** YYYY-MM-DD HH:MM */
  startsAt: string;
  endsAt: string;
  allDay: boolean;
  /** Bestehende Termine, die sich mit dem Vorschlag überschneiden */
  conflicts: string[];
}

/** Termin, dessen Löschen der Assistent vorschlägt. Gelöscht wird er erst nach Bestätigung durch die Person. */
export interface EventDeletion {
  id: number;
  title: string;
  location: string;
  /** YYYY-MM-DD HH:MM */
  startsAt: string;
  endsAt: string;
  allDay: boolean;
  /** Aufgaben, die an dem Termin hängen (sie bleiben beim Löschen bestehen) */
  linkedTasks: number;
}

/** Aufgabe, die der Assistent vorschlägt. Angelegt wird sie erst nach Bestätigung durch die Person. */
export interface TaskProposal {
  title: string;
  description: string;
  /** "high", "medium" oder "low" */
  priority: string;
  /** YYYY-MM-DD */
  dueDate: string | null;
  bucketId: number | null;
  bucketName: string | null;
  subtasks: string[];
}

export interface BucketOption {
  id: number;
  name: string;
  /** Farbschlüssel, leer = keine Farbe */
  color: string;
  openTasks: number;
}

/** Auswahl des Buckets für eine neue Aufgabe: die Person klickt einen Bucket in der Karte an. */
export interface BucketChoice {
  taskTitle: string;
  buckets: BucketOption[];
}

/** Eine Zeile einer vorgeschlagenen Änderung: was bisher galt und was gelten soll. */
export interface ActionChange {
  label: string;
  before: string | null;
  after: string | null;
}

/** Vorschlag, etwas Bestehendes zu ändern, abzuhaken oder zu löschen. Ausgeführt wird er erst nach Bestätigung. */
export interface AssistantAction {
  kind: "task_done" | "task_reopen" | "task_delete" | "task_update" | "event_update";
  id: number;
  title: string;
  bucket: string | null;
  dueDate: string | null;
  startsAt: string | null;
  endsAt: string | null;
  allDay: boolean;
  changes: ActionChange[];
  /** Bei Änderungen der vollständige neue Stand zum Speichern (TaskInput bzw. EventInput) */
  input: unknown;
}

/** Vorschlag für neue Ordner und Seiten der Dokumentation. Angelegt wird er erst nach Bestätigung durch die Person. */
export interface DocProposal {
  /** Zielordner oder -seite, null = Hauptebene */
  parentId: number | null;
  /** Pfad des Ziels zur Anzeige */
  parentPath: string;
  nodes: DocNodeSpec[];
  stats: DocStats;
  /** Oberste Einträge, deren Titel es dort schon gibt */
  existing: string[];
}

/** Vorschlag, eine bestehende Seite der Dokumentation zu ändern. Übernommen wird er erst nach Bestätigung durch die Person. */
export interface DocEdit {
  pageId: number;
  title: string;
  newTitle: string | null;
  /** Ordner, in dem die Seite liegt */
  path: string;
  /** Stand der Seite beim Vorschlag: ändert sie sich bis zur Bestätigung, wird nichts übernommen */
  baseUpdatedAt: string;
  ops: EditOp[];
  /** Die Seite nach der Änderung, Abschnitt für Abschnitt, mit Kennzeichnung von Neuem und Entfallendem */
  lines: EditLine[];
  stats: EditStats;
}

/** Ein Schritt im Arbeitsplan des Assistenten bei größeren Aufträgen. */
export interface PlanItem {
  title: string;
  status: "pending" | "in_progress" | "done";
}

/** Was der Assistent während der Arbeit meldet: einen erledigten Schritt oder den aktuellen Stand seines Plans. */
type Progress =
  | { kind: "step"; text: string }
  | { kind: "plan"; items: PlanItem[] }
  /** Ein Stück der Antwort, das gerade geschrieben wird */
  | { kind: "text"; text: string }
  /** Arbeitsnotiz: was der Assistent vor einem Werkzeugaufruf geschrieben hat */
  | { kind: "thought"; text: string }
  /** Die Arbeit beginnt von vorn: bisher gestreamter Text gilt nicht mehr */
  | { kind: "restart" }
  /** Ein Plan der Person (Schritte, die ihr gemeinsam abarbeitet) hat sich geändert */
  | { kind: "workplan" };

/** Was während der Arbeit live gemeldet wird, außer Schritten und Plan. */
export interface LiveHandlers {
  /** Ein Stück Text der Antwort (wächst an) */
  onText?: (chunk: string) => void;
  /** Eine Arbeitsnotiz des Assistenten, die den bisherigen Zwischentext ersetzt */
  onThought?: (text: string) => void;
  /** Die Arbeit beginnt von vorn */
  onRestart?: () => void;
  /** Ein Plan wurde angelegt oder geändert: das Panel zeigt den neuen Stand */
  onWorkplan?: () => void;
}

export interface AssistantAnswer {
  text: string;
  /** Was der Assistent nachgeschlagen hat */
  steps: string[];
  /** Gelesene Seiten und Notizen */
  sources: AssistantSource[];
  /** Alles, was er gelesen hat (auch Aufgaben und Termine), mit dem Stand beim Lesen */
  reads?: ReadItem[];
  /** Vorgeschlagene Termine: noch nicht eingetragen */
  proposals: EventProposal[];
  /** Termine, deren Löschen vorgeschlagen wird: noch nicht gelöscht */
  deletions: EventDeletion[];
  /** Vorgeschlagene Aufgaben: noch nicht angelegt */
  tasks: TaskProposal[];
  /** Bucket-Auswahl, bevor eine Aufgabe vorgeschlagen wird */
  choices: BucketChoice[];
  /** Vorgeschlagene Änderungen an Bestehendem: noch nicht ausgeführt */
  actions: AssistantAction[];
  /** Vorgeschlagene Ordner und Seiten für die Dokumentation: noch nicht angelegt */
  docs: DocProposal[];
  /** Vorgeschlagene Änderungen an bestehenden Seiten der Dokumentation: noch nicht übernommen */
  docEdits: DocEdit[];
  /** Verbrauch dieser Antwort, alle Runden zusammen */
  usage?: TokenUsage;
  /** Arbeitsplan am Ende, leer bei einfachen Fragen */
  plan?: PlanItem[];
  /** Das Modell, das geantwortet hat */
  model?: string;
}

/** Eine Datei, die die Person an ihre Nachricht gehängt hat. Sie liegt schon als Anhang in der Datenbank; das Backend liest sie über die id. */
export interface ChatFile {
  id: number;
  name: string;
  mime: string;
  size: number;
}

/** Verbrauch einer Antwort in Token, so wie Claude Code ihn meldet. Kosten gibt es nicht: Claude Code läuft über dein Konto. */
export interface TokenUsage {
  requests: number;
  /** Eingabe ohne Zwischenspeicher */
  inputTokens: number;
  /** In den Zwischenspeicher geschrieben */
  cacheWriteTokens: number;
  /** Aus dem Zwischenspeicher gelesen */
  cacheReadTokens: number;
  outputTokens: number;
}

export interface ChatTurn {
  role: "user" | "assistant";
  text: string;
  files?: ChatFile[];
  /** Bei Antworten: welches Modell geantwortet hat (bei „Auto“ bleibt eine Sonnet-Arbeit bei Sonnet) */
  model?: string;
  /** Bei Antworten: was der Assistent dabei gelesen hat, mit dem Stand beim Lesen */
  reads?: ReadItem[];
}

/** So viele Dateien darf eine Nachricht tragen (passt zum Backend) */
export const MAX_CHAT_FILES = 5;

/** Ereignis, mit dem die Einstellungen das Panel auffordern, den Zustand neu zu laden. */
export const ASSISTANT_CHANGED_EVENT = "wz-assistant-changed";

const announce = () => window.dispatchEvent(new Event(ASSISTANT_CHANGED_EVENT));

// Im Browser-Preview gibt es kein Backend: Der Zustand liegt im Speicher, Antworten sind feste Beispiele.
let previewModel: string = DEFAULT_ASSISTANT_MODEL;

export const assistantStatus = (): Promise<AssistantStatus> =>
  inTauri ? invoke("assistant_status") : Promise.resolve({ model: previewModel, available: true, cliPath: "claude", configuredPath: "" });

/** Pfad zu Claude Code, wenn die App es nicht von selbst findet (leer = automatisch suchen). */
export async function setAssistantCliPath(path: string): Promise<void> {
  if (inTauri) await invoke("set_assistant_cli_path", { path });
  announce();
}

/** Prüft Claude Code mit einer winzigen Frage: Es lässt sich starten, ist angemeldet und antwortet. Verbraucht ein klein wenig vom Nutzungskontingent. */
export const checkAssistant = (): Promise<AssistantCheck> => (inTauri ? invoke("assistant_check") : Promise.resolve({ version: "Vorschau", answer: "OK" }));

export async function setAssistantModel(model: string): Promise<void> {
  if (inTauri) await invoke("set_assistant_model", { model });
  else previewModel = model;
  announce();
}

/**
 * Stellt dem Assistenten die Frage (mit dem bisherigen Verlauf). `onStep` meldet laufend, was er gerade nachschlägt.
 * Die Antwort kommt als Ganzes, wenn er fertig ist.
 */
export function askAssistant(history: ChatTurn[], projectId: number | null, planId: number | null, onStep: (step: string) => void, onPlan: (items: PlanItem[]) => void = () => {}, live: LiveHandlers = {}): Promise<AssistantAnswer> {
  // Beispielwerte nur für die Vorschau im Browser
  if (!inTauri) {
    const last = [...history].reverse().find((m) => m.role === "user")?.text ?? "";
    if (/dossier|plan|struktur/i.test(last)) return previewPlanned(onStep, onPlan);
  }
  // Vorschau im Browser: vor jedem Schritt eine Arbeitsnotiz, damit der Verlauf zu sehen ist
  const previewStep = (step: string) => {
    live.onThought?.(`Ich schaue nach: ${step.charAt(0).toLowerCase()}${step.slice(1)}.`);
    onStep(step);
  };
  if (!inTauri) return previewAnswer(history, previewStep).then((answer) => ({ ...answer, model: "claude-haiku-5-5", usage: { requests: 1, inputTokens: 8, cacheWriteTokens: 840, cacheReadTokens: 9329, outputTokens: 142 } }));
  const now = new Date();
  const stamp = toDateTimeStr(now);
  const channel = new Channel<Progress>();
  channel.onmessage = (event) => {
    switch (event.kind) {
      case "plan":
        return onPlan(event.items);
      case "step":
        return onStep(event.text);
      case "text":
        return live.onText?.(event.text);
      case "thought":
        return live.onThought?.(event.text);
      case "restart":
        return live.onRestart?.();
      case "workplan":
        return live.onWorkplan?.();
    }
  };
  return invoke("assistant_ask", {
    history,
    today: stamp.slice(0, 10),
    // Das Datum steht im Systemtext, die Uhrzeit holt sich der Assistent nur bei Bedarf (so bleibt der Zwischenspeicher gültig)
    nowLabel: formatLongDay(now),
    time: stamp.slice(11),
    projectId,
    planId,
    onStep: channel,
  });
}

/** Bricht die laufende Arbeit ab: nach der laufenden Anfrage kommt, was bis dahin entstanden ist. */
export const cancelAssistant = async (): Promise<void> => {
  if (inTauri) await invoke("assistant_cancel");
};
