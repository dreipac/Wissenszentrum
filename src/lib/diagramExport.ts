/**
 * Diagramm als SVG und PNG. Die Zeichenfläche selbst besteht aus HTML; für die Ausgabe wird das Diagramm hier noch
 * einmal als eigenständiges SVG gezeichnet, mit den Farben des gerade gewählten Farbschemas fest eingesetzt.
 */
import { createElement } from "react";
import { flushSync } from "react-dom";
import { createRoot } from "react-dom/client";
import { iconById } from "../components/diagrams/icons";
import { arrowHead, edgeGeometry, hasArrowAt } from "./diagramGeometry";
import { boundsOf, nodeLabel, type ColorId, type DEdge, type DNode, type DiagramDoc } from "./diagrams";

interface Palette {
  bg: string;
  card: string;
  border: string;
  text: string;
  muted: string;
  faint: string;
  positive: string;
  negative: string;
  colors: Record<string, string>;
}

const FONT = `"Segoe UI", system-ui, -apple-system, Roboto, sans-serif`;

/** Die Farben des Farbschemas, wie sie gerade gelten. */
function readPalette(): Palette {
  const css = getComputedStyle(document.documentElement);
  const v = (name: string, fallback: string) => css.getPropertyValue(name).trim() || fallback;
  const colors: Record<string, string> = {};
  for (const c of ["blue", "green", "amber", "red", "purple", "pink", "teal", "gray"]) colors[c] = v(`--bucket-${c}`, "#8d8d8d");
  return {
    bg: v("--bg-app", "#1a1a1a"),
    card: v("--bg-card", "#1f1f1f"),
    border: v("--border-strong", "#3a3a3a"),
    text: v("--text", "#f0f0f0"),
    muted: v("--text-muted", "#9a9a9a"),
    faint: v("--text-faint", "#6b6b6b"),
    positive: v("--positive", "#4ade80"),
    negative: v("--negative", "#ff6b6b"),
    colors,
  };
}

const hex = (c: string): [number, number, number] | null => {
  const m = /^#([0-9a-f]{6})$/i.exec(c.trim());
  if (!m) return null;
  const n = parseInt(m[1], 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
};

/** Mischt `a` zu `pct` Prozent in `b`; Farben, die kein #rrggbb sind, bleiben unverändert. */
function mix(a: string, b: string, pct: number): string {
  const x = hex(a);
  const y = hex(b);
  if (!x || !y) return a;
  const t = pct / 100;
  const to = (i: number) => Math.round(x[i] * t + y[i] * (1 - t)).toString(16).padStart(2, "0");
  return `#${to(0)}${to(1)}${to(2)}`;
}

const esc = (s: string) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");

let measureCtx: CanvasRenderingContext2D | null = null;

function width(text: string, size: number, weight: number): number {
  measureCtx ??= document.createElement("canvas").getContext("2d");
  if (!measureCtx) return text.length * size * 0.55;
  measureCtx.font = `${weight} ${size}px ${FONT}`;
  return measureCtx.measureText(text).width;
}

/** Bricht Text an Wortgrenzen auf die Breite um; Zeilenumbrüche des Textes bleiben erhalten. */
function wrap(text: string, max: number, size: number, weight: number): string[] {
  const lines: string[] = [];
  for (const paragraph of text.split("\n")) {
    let line = "";
    for (const word of paragraph.split(/\s+/).filter(Boolean)) {
      const next = line ? `${line} ${word}` : word;
      if (line && width(next, size, weight) > max) {
        lines.push(line);
        line = word;
      } else line = next;
    }
    lines.push(line);
  }
  return lines;
}

/** Das Innere eines Symbols als SVG-Text: die Symbole sind React-Komponenten und werden einmal verdeckt gezeichnet. */
function iconMarkup(id: string): string {
  const Icon = iconById(id);
  if (!Icon) return "";
  const host = document.createElement("div");
  const root = createRoot(host);
  flushSync(() => root.render(createElement(Icon, { size: 24 })));
  const inner = host.querySelector("svg")?.innerHTML ?? "";
  root.unmount();
  return inner;
}

function icon(id: string, x: number, y: number, size: number, color: string): string {
  const inner = iconMarkup(id);
  if (!inner) return "";
  return `<g transform="translate(${x} ${y}) scale(${size / 24})" fill="none" stroke="${color}" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">${inner}</g>`;
}

function textLines(lines: string[], x: number, y: number, size: number, weight: number, fill: string, anchor: "start" | "middle", lineHeight = 1.3): string {
  const spans = lines.map((l, i) => `<tspan x="${x}" y="${y + i * size * lineHeight}">${esc(l)}</tspan>`).join("");
  return `<text font-family='${FONT}' font-size="${size}" font-weight="${weight}" fill="${fill}" text-anchor="${anchor}" dominant-baseline="hanging">${spans}</text>`;
}

function renderNode(n: DNode, p: Palette): string {
  const accent = n.color ? p.colors[n.color as Exclude<ColorId, "">] : "";
  const fill = accent ? mix(accent, p.card, n.shape === "frame" ? 7 : 16) : n.shape === "frame" ? mix(p.text, p.bg, 3) : p.card;
  const stroke = accent ? mix(accent, p.card, 70) : p.border;
  const title = n.title.trim();
  let body = "";
  let shape = "";

  const inset = 0.75;
  switch (n.shape) {
    case "ellipse":
      shape = `<ellipse cx="${n.x + n.w / 2}" cy="${n.y + n.h / 2}" rx="${n.w / 2 - inset}" ry="${n.h / 2 - inset}"`;
      break;
    case "diamond":
      shape = `<polygon points="${n.x + n.w / 2},${n.y + inset} ${n.x + n.w - inset},${n.y + n.h / 2} ${n.x + n.w / 2},${n.y + n.h - inset} ${n.x + inset},${n.y + n.h / 2}" stroke-linejoin="round"`;
      break;
    case "pill":
      shape = `<rect x="${n.x + inset}" y="${n.y + inset}" width="${n.w - 1.5}" height="${n.h - 1.5}" rx="${Math.min(n.h, n.w) / 2}"`;
      break;
    case "text":
      shape = "";
      break;
    case "frame":
      shape = `<rect x="${n.x + inset}" y="${n.y + inset}" width="${n.w - 1.5}" height="${n.h - 1.5}" rx="12" stroke-dasharray="6 5"`;
      break;
    case "card":
      shape = `<rect x="${n.x + inset}" y="${n.y + inset}" width="${n.w - 1.5}" height="${n.h - 1.5}" rx="10"`;
      break;
    default:
      shape = `<rect x="${n.x + inset}" y="${n.y + inset}" width="${n.w - 1.5}" height="${n.h - 1.5}" rx="${n.shape === "note" ? 4 : 8}"`;
  }
  if (shape) shape += ` fill="${fill}" stroke="${stroke}" stroke-width="1.5"/>`;

  if (n.shape === "card") {
    const pad = 14;
    const hasIcon = Boolean(iconById(n.icon));
    const textX = n.x + pad + (hasIcon ? 38 : 0);
    const lines = wrap(title || nodeLabel(n), n.w - pad * 2 - (hasIcon ? 38 : 0), 14, 600).slice(0, 3);
    const block = lines.length * 14 * 1.3 + (n.symbol ? 18 : 0);
    const top = n.y + (n.h - block) / 2;
    if (hasIcon) {
      body += `<rect x="${n.x + pad}" y="${n.y + n.h / 2 - 16}" width="32" height="32" rx="8" fill="${accent ? mix(accent, p.card, 22) : mix(p.text, p.card, 8)}"/>`;
      body += icon(n.icon, n.x + pad + 8, n.y + n.h / 2 - 8, 16, accent || p.muted);
    }
    body += textLines(lines, textX, top, 14, 600, p.text, "start");
    if (n.symbol) body += `<text x="${textX}" y="${top + lines.length * 14 * 1.3 + 3}" font-family='${FONT}' font-size="10.5" font-weight="700" fill="${p.muted}" dominant-baseline="hanging">${esc(n.symbol)}</text>`;
  } else if (n.shape === "frame") {
    const hasIcon = Boolean(iconById(n.icon));
    if (hasIcon) body += icon(n.icon, n.x + 14, n.y + 11, 13, p.muted);
    body += textLines([title || "Rahmen"], n.x + 14 + (hasIcon ? 20 : 0), n.y + 12, 12.5, 600, p.muted, "start");
  } else if (n.shape === "note") {
    const lines = wrap(title, n.w - 28, 13.5, 500).slice(0, Math.floor((n.h - 24) / 17.5));
    body += textLines(lines, n.x + 14, n.y + 12, 13.5, 500, p.text, "start", 1.3);
  } else {
    const size = n.shape === "text" ? 15 : 14;
    const lines = wrap(title || (n.shape === "text" ? "Text" : ""), n.w - 28, size, n.shape === "text" ? 500 : 600).slice(0, 5);
    const hasIcon = Boolean(iconById(n.icon));
    const block = lines.length * size * 1.3 + (hasIcon ? 24 : 0) + (n.symbol ? 16 : 0);
    let y = n.y + (n.h - block) / 2;
    if (hasIcon) {
      body += icon(n.icon, n.x + n.w / 2 - 9, y, 18, accent || p.muted);
      y += 24;
    }
    body += textLines(lines, n.x + n.w / 2, y, size, n.shape === "text" ? 500 : 600, p.text, "middle");
    if (n.symbol) body += `<text x="${n.x + n.w / 2}" y="${y + lines.length * size * 1.3 + 3}" font-family='${FONT}' font-size="10.5" font-weight="700" fill="${p.muted}" text-anchor="middle" dominant-baseline="hanging">${esc(n.symbol)}</text>`;
  }
  return shape + body;
}

function edgeStroke(e: DEdge, p: Palette): string {
  if (e.color) return p.colors[e.color];
  if (e.polarity === "negative") return p.negative;
  return mix(p.text, p.bg, 42);
}

function renderEdge(e: DEdge, a: DNode, b: DNode, p: Palette): string {
  const geo = edgeGeometry(a, b, e);
  const stroke = edgeStroke(e, p);
  let out = `<path d="${geo.d}" fill="none" stroke="${stroke}" stroke-width="1.8"${e.dash ? ' stroke-dasharray="7 6"' : ""}/>`;
  if (hasArrowAt(e.arrow, "end")) out += `<path d="${arrowHead(geo.end, geo.endDir)}" fill="${stroke}"/>`;
  if (hasArrowAt(e.arrow, "start")) out += `<path d="${arrowHead(geo.start, geo.startDir)}" fill="${stroke}"/>`;
  const label = e.label ? `${e.polarity === "negative" ? "− " : e.polarity === "positive" ? "+ " : ""}${e.label}` : "";
  if (label) {
    const w = width(label, 11, 500) + 18;
    out += `<rect x="${geo.mid.x - w / 2}" y="${geo.mid.y - 10}" width="${w}" height="20" rx="10" fill="${p.bg}" stroke="${e.polarity === "negative" ? mix(p.negative, p.bg, 45) : p.border}"/>`;
    out += `<text x="${geo.mid.x}" y="${geo.mid.y}" font-family='${FONT}' font-size="11" font-weight="500" fill="${e.polarity === "negative" ? p.negative : p.muted}" text-anchor="middle" dominant-baseline="central">${esc(label)}</text>`;
  }
  return out;
}

export interface RenderedDiagram {
  svg: string;
  width: number;
  height: number;
}

/** Zeichnet das ganze Diagramm als eigenständiges SVG, mit Rand ringsum. */
export function renderSvg(doc: DiagramDoc, options: { background?: boolean } = {}): RenderedDiagram {
  const p = readPalette();
  const margin = 40;
  const box = boundsOf(doc.nodes) ?? { x: 0, y: 0, w: 200, h: 120 };
  const w = Math.ceil(box.w + margin * 2);
  const h = Math.ceil(box.h + margin * 2);
  const ox = margin - box.x;
  const oy = margin - box.y;
  const nodes = new Map(doc.nodes.map((n) => [n.id, n]));

  const frames = doc.nodes.filter((n) => n.shape === "frame").map((n) => renderNode(n, p));
  const edges = doc.edges.flatMap((e) => {
    const a = nodes.get(e.from);
    const b = nodes.get(e.to);
    return a && b ? [renderEdge(e, a, b, p)] : [];
  });
  const others = doc.nodes.filter((n) => n.shape !== "frame").map((n) => renderNode(n, p));

  const svg =
    `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}">` +
    (options.background === false ? "" : `<rect width="${w}" height="${h}" fill="${p.bg}"/>`) +
    `<g transform="translate(${ox} ${oy})">${frames.join("")}${edges.join("")}${others.join("")}</g></svg>`;
  return { svg, width: w, height: h };
}

/** SVG als PNG-Bytes; bei sehr großen Diagrammen wird die Auflösung gesenkt, damit die Bildfläche nicht zu groß wird. */
export async function svgToPng(rendered: RenderedDiagram, scale = 2): Promise<Uint8Array> {
  const maxSide = 8000;
  const s = Math.min(scale, maxSide / Math.max(rendered.width, rendered.height));
  const image = new Image();
  const loaded = new Promise<void>((resolve, reject) => {
    image.onload = () => resolve();
    image.onerror = () => reject("Das Bild konnte nicht erzeugt werden.");
  });
  image.src = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(rendered.svg)}`;
  await loaded;
  const canvas = document.createElement("canvas");
  canvas.width = Math.round(rendered.width * s);
  canvas.height = Math.round(rendered.height * s);
  const ctx = canvas.getContext("2d");
  if (!ctx) throw "Das Bild konnte nicht erzeugt werden.";
  ctx.drawImage(image, 0, 0, canvas.width, canvas.height);
  const blob = await new Promise<Blob | null>((resolve) => canvas.toBlob(resolve, "image/png"));
  if (!blob) throw "Das Bild konnte nicht erzeugt werden.";
  return new Uint8Array(await blob.arrayBuffer());
}
