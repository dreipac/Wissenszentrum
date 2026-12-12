import { useCallback, useEffect, useState } from "react";
import { listDiagrams } from "./api/diagrams";
import { onChange } from "./changes";
import type { Diagram } from "./diagrams";

/** Alle Diagramme samt Inhalt, zuletzt bearbeitete zuerst. Lädt bei Änderungen automatisch neu. */
export function useDiagrams() {
  const [diagrams, setDiagrams] = useState<Diagram[]>([]);
  const [loaded, setLoaded] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(async () => {
    try {
      setDiagrams(await listDiagrams());
      setError(null);
    } catch (e) {
      setError(String(e));
    } finally {
      setLoaded(true);
    }
  }, []);

  useEffect(() => {
    void load();
    return onChange("diagrams", () => void load());
  }, [load]);

  return { diagrams, loaded, error };
}
