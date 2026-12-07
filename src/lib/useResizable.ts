import { useCallback, useEffect, useRef, useState, type KeyboardEvent, type PointerEvent } from "react";

export interface ResizableOptions {
  /** Name, unter dem die Breite gemerkt wird */
  name: string;
  /** Breite ohne Zutun der Person */
  initial: number;
  min: number;
  max: number;
  /** Die Leiste liegt rechts vom Inhalt: der Griff sitzt links, und ein Zug nach links macht sie breiter */
  fromRight?: boolean;
  /** So viel Breite des Fensters bleibt für den übrigen Inhalt frei */
  reserve?: number;
}

const KEY = "wz-width-";
const STEP = 16;

const clamp = (value: number, min: number, max: number) => Math.min(max, Math.max(min, value));

/** Die größte erlaubte Breite: die Obergrenze, aber so, dass dem Rest des Fensters `reserve` bleibt. */
const limit = ({ min, max, reserve = 640 }: ResizableOptions) => Math.max(min, Math.min(max, window.innerWidth - reserve));

function load(options: ResizableOptions): number {
  try {
    const saved = Number(localStorage.getItem(KEY + options.name));
    if (Number.isFinite(saved) && saved > 0) return clamp(Math.round(saved), options.min, options.max);
  } catch {
    /* Merken ist nur Komfort */
  }
  return options.initial;
}

/**
 * Eine Leiste, deren Breite man mit der Maus ziehen kann. Die Breite bleibt gemerkt; ein Doppelklick auf den Griff stellt die
 * Standardbreite wieder her, und mit den Pfeiltasten lässt er sich auch ohne Maus bedienen. Gezogen wird mit Pointer-Ereignissen
 * (Maus, Stift, Touch).
 */
export function useResizable(options: ResizableOptions) {
  const { name, initial, min, max, fromRight = false } = options;
  const [stored, setStored] = useState(() => load(options));
  const [dragging, setDragging] = useState(false);
  const start = useRef<{ x: number; width: number } | null>(null);
  const opts = useRef(options);
  opts.current = options;

  // Die gezeigte Breite passt sich dem Fenster an, ohne den gemerkten Wert zu verändern
  const [bound, setBound] = useState(() => limit(options));
  useEffect(() => {
    const onResize = () => setBound(limit(opts.current));
    onResize();
    window.addEventListener("resize", onResize);
    return () => window.removeEventListener("resize", onResize);
  }, [min, max, options.reserve]);

  const width = clamp(stored, min, bound);

  const commit = useCallback(
    (next: number) => {
      const value = clamp(Math.round(next), opts.current.min, limit(opts.current));
      setStored(value);
      try {
        localStorage.setItem(KEY + name, String(value));
      } catch {
        /* Merken ist nur Komfort */
      }
    },
    [name],
  );

  const onPointerDown = (e: PointerEvent<HTMLElement>) => {
    if (e.button !== 0) return;
    e.preventDefault();
    e.currentTarget.setPointerCapture(e.pointerId);
    start.current = { x: e.clientX, width };
    setDragging(true);
  };

  const onPointerMove = (e: PointerEvent<HTMLElement>) => {
    const from = start.current;
    if (!from) return;
    const delta = e.clientX - from.x;
    commit(fromRight ? from.width - delta : from.width + delta);
  };

  const end = (e: PointerEvent<HTMLElement>) => {
    if (!start.current) return;
    start.current = null;
    setDragging(false);
    if (e.currentTarget.hasPointerCapture(e.pointerId)) e.currentTarget.releasePointerCapture(e.pointerId);
  };

  const onKeyDown = (e: KeyboardEvent<HTMLElement>) => {
    const grow = fromRight ? "ArrowLeft" : "ArrowRight";
    const shrink = fromRight ? "ArrowRight" : "ArrowLeft";
    if (e.key === grow) commit(width + STEP);
    else if (e.key === shrink) commit(width - STEP);
    else if (e.key === "Home") commit(min);
    else if (e.key === "End") commit(max);
    else return;
    e.preventDefault();
  };

  const reset = () => commit(initial);

  // Während des Ziehens bleibt der Zeiger überall ein Ziehzeiger, und Text wird nicht markiert
  useEffect(() => {
    if (!dragging) return;
    document.documentElement.classList.add("resizing");
    return () => document.documentElement.classList.remove("resizing");
  }, [dragging]);

  return {
    width,
    dragging,
    handle: { onPointerDown, onPointerMove, onPointerUp: end, onPointerCancel: end, onKeyDown, onDoubleClick: reset, min, max, value: width, side: fromRight ? ("left" as const) : ("right" as const) },
  };
}

export type ResizeHandleProps = ReturnType<typeof useResizable>["handle"] & { dragging: boolean; label: string };
