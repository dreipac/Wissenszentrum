/** Vorlagen für neue Diagramme: ein Anfang, der sich sofort ändern lässt. */
import { makeEdge, makeNode, type DEdge, type DNode, type DiagramDoc, type Shape } from "./diagrams";

export interface Template {
  id: string;
  label: string;
  hint: string;
  build: () => DiagramDoc;
}

const node = (shape: Shape, x: number, y: number, title: string, over: Partial<DNode> = {}) => makeNode(shape, { x, y }, { title, ...over });

/** Verbindet Elemente nach der Reihenfolge ihrer Titel-Paare. */
const link = (pairs: [DNode, DNode][], over: Partial<DEdge> = {}) => pairs.map(([a, b]) => makeEdge(a.id, b.id, over));

function organigramm(): DiagramDoc {
  const head = node("card", 0, 0, "Geschäftsleitung", { icon: "crown", color: "purple" });
  const a = node("card", -240, 160, "Abteilung A", { icon: "users", color: "blue" });
  const b = node("card", 0, 160, "Abteilung B", { icon: "users", color: "teal" });
  const c = node("card", 240, 160, "Abteilung C", { icon: "users", color: "green" });
  return {
    nodes: [head, a, b, c],
    edges: link([[head, a], [head, b], [head, c]], { line: "elbow", arrow: "none" }),
  };
}

function prozess(): DiagramDoc {
  const start = node("pill", 0, 0, "Start", { color: "green" });
  const task = node("rect", 0, 120, "Anfrage prüfen");
  const check = node("diamond", 0, 250, "Vollständig?", { color: "amber" });
  const done = node("rect", 0, 410, "Bearbeiten");
  const back = node("rect", 260, 270, "Rückfrage stellen");
  const end = node("pill", 0, 530, "Ende", { color: "gray" });
  return {
    nodes: [start, task, check, done, back, end],
    edges: [...link([[start, task], [task, check], [done, end]], { line: "straight" }), makeEdge(check.id, done.id, { label: "ja", line: "straight" }), makeEdge(check.id, back.id, { label: "nein", line: "elbow" }), makeEdge(back.id, task.id, { line: "elbow", dash: true })],
  };
}

function wirkungskette(): DiagramDoc {
  const event = node("card", 0, 0, "Ereignis", { icon: "zap", color: "amber" });
  const assumption = node("card", 300, 0, "Annahme", { icon: "lightbulb", color: "purple" });
  const reaction = node("card", 600, 0, "Reaktion", { icon: "activity", color: "teal" });
  const risk = node("card", 300, 150, "Risiko", { icon: "shield-alert", color: "red" });
  return {
    nodes: [event, assumption, reaction, risk],
    edges: [makeEdge(event.id, assumption.id, { label: "führt zu", polarity: "positive" }), makeEdge(assumption.id, reaction.id, { label: "treibt", polarity: "positive" }), makeEdge(risk.id, assumption.id, { label: "bremst", polarity: "negative", dash: true })],
  };
}

function netzwerk(): DiagramDoc {
  const cloud = node("ellipse", 0, 0, "Internet", { icon: "globe", color: "blue" });
  const fw = node("rect", 0, 130, "Firewall", { icon: "shield", color: "red" });
  const core = node("rect", 0, 260, "Core-Switch", { icon: "network" });
  const srv = node("card", -200, 400, "Server", { icon: "server", color: "teal" });
  const wifi = node("card", 200, 400, "WLAN", { icon: "wifi", color: "green" });
  return {
    nodes: [cloud, fw, core, srv, wifi],
    edges: link([[cloud, fw], [fw, core], [core, srv], [core, wifi]], { line: "elbow", arrow: "both" }),
  };
}

export const TEMPLATES: Template[] = [
  { id: "empty", label: "Leer", hint: "Eine freie Fläche", build: () => ({ nodes: [], edges: [] }) },
  { id: "org", label: "Organigramm", hint: "Leitung mit Abteilungen", build: organigramm },
  { id: "flow", label: "Ablauf", hint: "Schritte mit einer Entscheidung", build: prozess },
  { id: "net", label: "Netzwerk", hint: "Internet bis zu den Geräten", build: netzwerk },
  { id: "chain", label: "Wirkungskette", hint: "Ereignis, Annahme, Reaktion, Risiko", build: wirkungskette },
];
