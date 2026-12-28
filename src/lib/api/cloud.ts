import { invoke } from "@tauri-apps/api/core";
import type { CloudInspect, CloudStatus } from "../cloud";
import { inTauri } from "./runtime";

// Im Browser-Preview ohne Tauri gibt es keinen Server: Der Abschnitt zeigt dann, dass der Abgleich nicht verfügbar ist.
const preview: CloudStatus = {
  available: false,
  signedIn: false,
  email: null,
  needsConnect: false,
  pending: 0,
  syncing: false,
  lastSyncedAt: null,
  error: null,
  offline: false,
  needsLogin: false,
  report: null,
  deviceName: "",
  tokenPlace: "file",
  localPages: 0,
  localDiagrams: 0,
};

// Zum Ansehen der Zustände lässt sich im localStorage "wz-preview-cloud" mit einem JSON-Teil von CloudStatus setzen,
// z. B. {"available":true,"signedIn":true,"email":"a@b.c","pending":3}
const previewStatus = (): CloudStatus => {
  try {
    return { ...preview, ...JSON.parse(localStorage.getItem("wz-preview-cloud") ?? "{}") };
  } catch {
    return preview;
  }
};

export const getCloudStatus = (): Promise<CloudStatus> => (inTauri ? invoke("cloud_status") : Promise.resolve(previewStatus()));
export const cloudLogin = (email: string, password: string): Promise<CloudStatus> => invoke("cloud_login", { email, password });
export const cloudLogout = (): Promise<CloudStatus> => invoke("cloud_logout");
export const cloudInspect = (): Promise<CloudInspect> => invoke("cloud_inspect");
/** `replace`: lokale Daten durch den Stand des Servers ersetzen (vorher gesichert); `merge`: zusammenführen */
export const cloudConnect = (mode: "merge" | "replace"): Promise<CloudStatus> => invoke("cloud_connect", { mode });
export const cloudSync = (): Promise<CloudStatus> => (inTauri ? invoke("cloud_sync") : Promise.resolve(previewStatus()));
