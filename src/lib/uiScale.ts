import { getCurrentWebview } from "@tauri-apps/api/webview";

/** Größe der ganzen Oberfläche in Prozent. Gilt je Rechner (wie das Farbschema), denn Bildschirme und Systeme skalieren verschieden. */
export const UI_SCALES = [90, 100, 110, 120, 130, 150] as const;

const KEY = "uiScale";

export function readUiScale(): number {
  try {
    const value = Number(localStorage.getItem(KEY));
    return (UI_SCALES as readonly number[]).includes(value) ? value : 100;
  } catch {
    return 100;
  }
}

const inTauri = () => "__TAURI_INTERNALS__" in window;

/** Stellt die Größe ein (und merkt sie sich, wenn `save` gesetzt ist). */
export async function applyUiScale(percent: number, save = true): Promise<void> {
  if (save) {
    try {
      localStorage.setItem(KEY, String(percent));
    } catch {
      /* Merken ist nur Komfort */
    }
  }
  if (inTauri()) await getCurrentWebview().setZoom(percent / 100);
}

/** Beim Start die gemerkte Größe setzen; Strg + 0 geht zu ihr zurück (nicht zu 100 %). */
export function setupUiScale(): void {
  if (!inTauri()) return;
  const saved = readUiScale();
  if (saved !== 100) void applyUiScale(saved, false);
  window.addEventListener("keydown", (e) => {
    if ((e.ctrlKey || e.metaKey) && !e.altKey && (e.key === "0" || e.code === "Numpad0")) {
      e.preventDefault();
      void applyUiScale(readUiScale(), false);
    }
  });
}
