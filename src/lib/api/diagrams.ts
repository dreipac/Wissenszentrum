import { invoke } from "@tauri-apps/api/core";
import { notifyChange } from "../changes";
import type { Diagram, DiagramDoc } from "../diagrams";
import { diagramsStore } from "./diagramsPreview";
import { inTauri } from "./runtime";

export const listDiagrams = (): Promise<Diagram[]> => (inTauri ? invoke("list_diagrams") : diagramsStore.list());

/** Nach jeder Änderung werden alle Ansichten benachrichtigt, die Diagramme zeigen (Liste, Suche, Trading). */
async function changed<T>(result: Promise<T>): Promise<T> {
  const value = await result;
  notifyChange("diagrams");
  return value;
}

/** `localOnly`: nicht synchronisieren (bleibt nur auf diesem Rechner). */
export const createDiagram = (title: string, localOnly = false): Promise<number> =>
  changed(inTauri ? invoke("create_diagram", { title, localOnly }) : diagramsStore.create(title, localOnly));

/** Zählt nicht als Bearbeitung des Diagramms. */
export const setDiagramLocalOnly = (id: number, localOnly: boolean): Promise<void> =>
  changed(inTauri ? invoke("set_diagram_local_only", { id, localOnly }) : diagramsStore.setLocalOnly(id, localOnly));

export const renameDiagram = (id: number, title: string): Promise<void> =>
  changed(inTauri ? invoke("rename_diagram", { id, title }) : diagramsStore.rename(id, title));

export const deleteDiagram = (id: number): Promise<void> =>
  changed(inTauri ? invoke("delete_diagram", { id }) : diagramsStore.remove(id));

export const duplicateDiagram = (id: number): Promise<number> =>
  changed(inTauri ? invoke("duplicate_diagram", { id }) : diagramsStore.duplicate(id));

/** Speichert den ganzen Inhalt in einem Zug und liefert den neuen Änderungszeitpunkt. */
export const saveDiagram = (id: number, doc: DiagramDoc): Promise<string> =>
  changed(inTauri ? invoke("save_diagram", { id, doc }) : diagramsStore.save(id, doc));
