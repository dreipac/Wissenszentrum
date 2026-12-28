import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { cloudConnect, cloudLogin, cloudLogout, cloudSync, getCloudStatus } from "./api/cloud";
import { changedData, type CloudStatus } from "./cloud";
import { notifyChange, onChange, type ChangeTopic } from "./changes";

/** Regelmäßig im Hintergrund abgleichen */
const TICK_MS = 60_000;
/** Nach einer lokalen Änderung kurz warten, damit nicht jeder Tastendruck einen Abgleich auslöst */
const AFTER_CHANGE_MS = 8_000;

const TOPICS: ChangeTopic[] = ["tasks", "events", "projects", "plans", "notes", "diagrams", "docs"];

interface CloudValue {
  status: CloudStatus | null;
  /** Eine vom Nutzer ausgelöste Aktion läuft */
  busy: boolean;
  error: string | null;
  /** Anzahl der Konfliktkopien, auf die der Nutzer noch hingewiesen wird */
  copies: number;
  dismissCopies: () => void;
  login: (email: string, password: string) => Promise<boolean>;
  logout: () => Promise<void>;
  connect: (mode: "merge" | "replace") => Promise<void>;
  syncNow: () => Promise<void>;
  refresh: () => Promise<void>;
}

const CloudContext = createContext<CloudValue | null>(null);

export function CloudProvider({ children }: { children: ReactNode }) {
  const [status, setStatus] = useState<CloudStatus | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [copies, setCopies] = useState(0);
  const ready = useRef(false);
  const running = useRef(false);
  /** Änderungen, die der Abgleich selbst meldet, lösen keinen neuen Abgleich aus */
  const quietUntil = useRef(0);

  const apply = useCallback((next: CloudStatus, fresh: boolean) => {
    setStatus(next);
    ready.current = next.available && next.signedIn && !next.needsConnect && !next.needsLogin;
    if (fresh && next.report) {
      if (next.report.copies > 0) setCopies((c) => c + next.report!.copies);
      // Was vom Server kam, muss in den offenen Ansichten erscheinen
      if (changedData(next.report)) {
        quietUntil.current = Date.now() + 1500;
        TOPICS.forEach(notifyChange);
      }
    }
  }, []);

  const refresh = useCallback(async () => {
    try {
      apply(await getCloudStatus(), false);
    } catch (e) {
      setError(String(e));
    }
  }, [apply]);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  /** Abgleich im Hintergrund: ohne Rückmeldung, wenn nichts zu tun ist oder schon einer läuft */
  const quiet = useCallback(async () => {
    if (!ready.current || running.current) return;
    running.current = true;
    try {
      apply(await cloudSync(), true);
    } catch {
      /* der Zustand steht beim nächsten Lesen im Status */
    } finally {
      running.current = false;
    }
  }, [apply]);

  // Gleich beim Start, dann regelmäßig und beim Zurückkehren ins Fenster
  useEffect(() => {
    const first = window.setTimeout(() => void quiet(), 1500);
    const timer = window.setInterval(() => void quiet(), TICK_MS);
    const onFocus = () => void quiet();
    window.addEventListener("focus", onFocus);
    return () => {
      window.clearTimeout(first);
      window.clearInterval(timer);
      window.removeEventListener("focus", onFocus);
    };
  }, [quiet]);

  // Nach eigenen Änderungen bald senden
  useEffect(() => {
    let pending: number | undefined;
    const schedule = () => {
      if (Date.now() < quietUntil.current) return;
      window.clearTimeout(pending);
      pending = window.setTimeout(() => void quiet(), AFTER_CHANGE_MS);
    };
    const offs = TOPICS.map((t) => onChange(t, schedule));
    return () => {
      window.clearTimeout(pending);
      offs.forEach((off) => off());
    };
  }, [quiet]);

  const run = useCallback(
    async (action: () => Promise<CloudStatus>, fresh = false): Promise<boolean> => {
      setBusy(true);
      setError(null);
      try {
        apply(await action(), fresh);
        return true;
      } catch (e) {
        setError(String(e));
        return false;
      } finally {
        setBusy(false);
      }
    },
    [apply],
  );

  const value = useMemo<CloudValue>(
    () => ({
      status,
      busy,
      error,
      copies,
      dismissCopies: () => setCopies(0),
      login: (email, password) => run(() => cloudLogin(email, password)),
      logout: async () => void (await run(cloudLogout)),
      connect: async (mode) => void (await run(() => cloudConnect(mode), true)),
      syncNow: async () => void (await run(cloudSync, true)),
      refresh,
    }),
    [status, busy, error, copies, run, refresh],
  );

  return <CloudContext.Provider value={value}>{children}</CloudContext.Provider>;
}

export function useCloud(): CloudValue {
  const value = useContext(CloudContext);
  if (!value) throw new Error("useCloud braucht einen CloudProvider.");
  return value;
}
