/** Ergebnis eines Abgleichs mit dem Server (so, wie das Backend es meldet) */
export interface CloudReport {
  /** Zeilen, die der Server übernommen hat */
  sent: number;
  /** Zeilen vom Server, die hier eingespielt wurden */
  received: number;
  /** Mit einer Änderung eines anderen Rechners zusammengeführt */
  merged: number;
  /** Eigene Fassungen, die als Kopie gesichert wurden, weil ein anderer Rechner dasselbe geändert hat */
  copies: number;
  kept: number;
  unresolved: number;
  errors: string[];
  pending: number;
}

export interface CloudStatus {
  /** Diese Version kennt einen Server */
  available: boolean;
  signedIn: boolean;
  email: string | null;
  /** Angemeldet, aber diese Datenbank war noch nie mit dem Server verbunden */
  needsConnect: boolean;
  /** Änderungen, die noch auf das Senden warten */
  pending: number;
  syncing: boolean;
  /** UTC, `YYYY-MM-DD HH:MM:SS` */
  lastSyncedAt: string | null;
  error: string | null;
  /** Der Fehler ist nur fehlende Verbindung: die Änderungen warten */
  offline: boolean;
  /** Die Anmeldung gilt nicht mehr */
  needsLogin: boolean;
  report: CloudReport | null;
  deviceName: string;
  tokenPlace: "keychain" | "file";
  /** Seiten und Ordner, die nur auf diesem Rechner bleiben */
  localPages: number;
  /** Diagramme, die nur auf diesem Rechner bleiben */
  localDiagrams: number;
}

export interface CloudInspect {
  /** Lebende Einträge auf dem Server (Gelöschtes zählt nicht) */
  serverRows: number;
  /** Einträge auf diesem Rechner, die abgeglichen würden */
  localRows: number;
}

/** Wie viel von dem, was ein Abgleich eingespielt hat, die Ansichten neu laden lässt */
export const changedData = (r: CloudReport | null): boolean => !!r && r.received + r.merged + r.copies > 0;

/** Ampel für die Anzeige: ok, pending (läuft oder wartet), problem oder none (nicht angemeldet) */
export const cloudTone = (s: CloudStatus | null): "none" | "ok" | "pending" | "problem" => {
  if (!s || !s.available || !s.signedIn || s.needsConnect || s.needsLogin) return s?.needsLogin ? "problem" : "none";
  return s.error && !s.offline ? "problem" : s.pending > 0 || s.offline || s.syncing ? "pending" : "ok";
};

export const cloudLabel = (s: CloudStatus): string =>
  s.syncing ? "Wird abgeglichen …" : s.offline ? "Offline: Änderungen warten" : s.error ? "Problem" : s.pending > 0 ? `${s.pending} ${s.pending === 1 ? "Änderung wartet" : "Änderungen warten"}` : "Aktuell";
