import { useCallback, useEffect, useReducer, useRef, useState } from "react";
import { saveDiagram } from "../../lib/api/diagrams";
import type { Diagram, DiagramDoc } from "../../lib/diagrams";

const HISTORY_LIMIT = 150;
const SAVE_DELAY_MS = 600;

export type SaveState = "saved" | "saving" | "error";

const sameDoc = (a: DiagramDoc, b: DiagramDoc) => a === b || JSON.stringify(a) === JSON.stringify(b);

/**
 * Der Stand eines geöffneten Diagramms: das Dokument, der Verlauf für Rückgängig und das automatische Speichern.
 *
 * Änderungen laufen auf zwei Wegen. `commit` ist ein abgeschlossener Schritt und wird ein Eintrag im Verlauf. Bei
 * einer laufenden Bewegung (Ziehen, Tippen) gilt `begin`, dann beliebig oft `live`, dann `end`: das Dokument folgt
 * sofort, in den Verlauf kommt aber nur ein einziger Schritt für die ganze Bewegung.
 */
export function useDiagramEditor(diagram: Diagram) {
  const initial: DiagramDoc = { nodes: diagram.nodes, edges: diagram.edges };
  const [doc, setDocState] = useState<DiagramDoc>(initial);
  const docRef = useRef(doc);
  const past = useRef<DiagramDoc[]>([]);
  const future = useRef<DiagramDoc[]>([]);
  const gestureBase = useRef<DiagramDoc | null>(null);
  const [, bump] = useReducer((n: number) => n + 1, 0);

  /** Zählt hoch, wenn die Ansicht den Inhalt neu einpassen soll */
  const [fitToken, setFitToken] = useState(0);
  const [save, setSave] = useState<SaveState>("saved");
  const [saveError, setSaveError] = useState<string | null>(null);
  const savedDoc = useRef(doc);
  const savedAt = useRef(diagram.updatedAt);
  /** Wie oft dieser Editor schon gespeichert hat */
  const saves = useRef(0);
  const saving = useRef(false);
  const timer = useRef<number | undefined>(undefined);
  const alive = useRef(true);

  const flush = useCallback(async () => {
    window.clearTimeout(timer.current);
    if (saving.current) return;
    const target = docRef.current;
    if (target === savedDoc.current) return;
    saving.current = true;
    if (alive.current) setSave("saving");
    try {
      savedAt.current = await saveDiagram(diagram.id, target);
      savedDoc.current = target;
      saves.current += 1;
      if (alive.current) {
        setSaveError(null);
        setSave(docRef.current === target ? "saved" : "saving");
      }
    } catch (e) {
      if (alive.current) {
        setSave("error");
        setSaveError(String(e));
      }
    } finally {
      saving.current = false;
    }
    // Hat sich währenddessen etwas geändert, gleich noch einmal
    if (docRef.current !== savedDoc.current && alive.current) timer.current = window.setTimeout(() => void flush(), SAVE_DELAY_MS);
  }, [diagram.id]);

  const schedule = useCallback(() => {
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => void flush(), SAVE_DELAY_MS);
  }, [flush]);

  const setDoc = useCallback(
    (next: DiagramDoc) => {
      docRef.current = next;
      setDocState(next);
      setSave("saving");
      schedule();
    },
    [schedule],
  );

  const commit = useCallback(
    (next: DiagramDoc) => {
      if (next === docRef.current) return;
      past.current.push(docRef.current);
      if (past.current.length > HISTORY_LIMIT) past.current.shift();
      future.current = [];
      setDoc(next);
      bump();
    },
    [setDoc],
  );

  const begin = useCallback(() => {
    gestureBase.current ??= docRef.current;
  }, []);

  const live = useCallback((next: DiagramDoc) => setDoc(next), [setDoc]);

  const end = useCallback(() => {
    const base = gestureBase.current;
    gestureBase.current = null;
    if (base && base !== docRef.current) {
      past.current.push(base);
      if (past.current.length > HISTORY_LIMIT) past.current.shift();
      future.current = [];
      bump();
    }
  }, []);

  const undo = useCallback(() => {
    const prev = past.current.pop();
    if (!prev) return;
    future.current.push(docRef.current);
    setDoc(prev);
    bump();
  }, [setDoc]);

  const redo = useCallback(() => {
    const next = future.current.pop();
    if (!next) return;
    past.current.push(docRef.current);
    setDoc(next);
    bump();
  }, [setDoc]);

  // Beim Verlassen und wenn das Fenster den Fokus verliert: ausstehende Änderungen sofort speichern
  useEffect(() => {
    alive.current = true;
    const onBlur = () => void flush();
    window.addEventListener("blur", onBlur);
    return () => {
      window.removeEventListener("blur", onBlur);
      alive.current = false;
      void flush();
    };
  }, [flush]);

  // Hat jemand anderes das Diagramm geändert (Abgleich, zweites Fenster, eine Vorlage, die gerade befüllt wurde) und
  // gibt es hier nichts Ungespeichertes, wird der neue Stand übernommen. Nach dem eigenen Speichern zählt nur, was
  // später als das eigene Speichern liegt: so überschreibt eine verspätet eintreffende ältere Liste nichts.
  useEffect(() => {
    if (docRef.current !== savedDoc.current || saving.current) return;
    if (diagram.updatedAt <= savedAt.current && saves.current > 0) return;
    const incoming: DiagramDoc = { nodes: diagram.nodes, edges: diagram.edges };
    if (diagram.updatedAt > savedAt.current) savedAt.current = diagram.updatedAt;
    if (sameDoc(incoming, docRef.current)) return;
    // Kam der Inhalt in eine noch leere Fläche (eine frisch befüllte Vorlage), soll die Ansicht ihn zeigen
    if (docRef.current.nodes.length === 0 && incoming.nodes.length > 0) setFitToken((t) => t + 1);
    past.current = [];
    future.current = [];
    savedDoc.current = incoming;
    docRef.current = incoming;
    setDocState(incoming);
    bump();
  }, [diagram.updatedAt, diagram.nodes, diagram.edges]);

  return {
    doc,
    docRef,
    commit,
    begin,
    live,
    end,
    undo,
    redo,
    canUndo: past.current.length > 0,
    canRedo: future.current.length > 0,
    fitToken,
    save,
    saveError,
    retrySave: () => void flush(),
  };
}

export type DiagramEditor = ReturnType<typeof useDiagramEditor>;
