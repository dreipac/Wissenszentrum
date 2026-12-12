import { invoke } from "@tauri-apps/api/core";
import { inTauri } from "./runtime";

/**
 * Öffnet eine Adresse im Standardprogramm (Browser oder Mailprogramm). Die App prüft sie vorher: nur http, https und
 * mailto. Im Browser-Preview ohne Tauri öffnet sich ein neuer Tab.
 */
export async function openExternal(url: string): Promise<void> {
  if (inTauri) return invoke("open_link", { url });
  window.open(url, "_blank", "noopener,noreferrer");
}
