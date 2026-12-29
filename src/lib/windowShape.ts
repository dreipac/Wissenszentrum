import { getCurrentWindow } from "@tauri-apps/api/window";

/**
 * Unter Linux hat das Fenster keine Rahmen vom System (das Fenster ist transparent, siehe `tauri.linux.conf.json`), deshalb
 * rundet die Oberfläche die Ecken selbst ab. Maximiert oder im Vollbild gibt es keine Rundung.
 * Unter Windows bleibt alles, wie es war.
 */
export function setupWindowShape(): void {
  if (!/Linux/.test(navigator.userAgent) || /Android/.test(navigator.userAgent)) return;
  if (!("__TAURI_INTERNALS__" in window)) return;
  const root = document.documentElement;
  root.classList.add("rounded-window");
  const win = getCurrentWindow();
  const update = async () => {
    try {
      const flat = (await win.isMaximized()) || (await win.isFullscreen());
      root.classList.toggle("window-flat", flat);
    } catch {
      /* ohne Fensterzugriff bleibt die Rundung */
    }
  };
  void update();
  void win.onResized(() => void update());
}
