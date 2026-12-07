import { useCallback, useEffect, useRef, useState } from "react";
import { listPlans } from "./api/plans";
import { onChange } from "./changes";
import type { Plan } from "./plans";

/** Die Pläne eines Projekts. Lädt bei Änderungen automatisch neu, auch wenn der Assistent einen Plan ändert. */
export function usePlans(projectId: number | null) {
  const [plans, setPlans] = useState<Plan[]>([]);
  const [loaded, setLoaded] = useState(false);
  /** Nur die Antwort der jüngsten Anfrage zählt: ein Projektwechsel macht frühere hinfällig */
  const latest = useRef(0);

  const load = useCallback(async () => {
    const mine = ++latest.current;
    if (projectId === null) {
      setPlans([]);
      setLoaded(true);
      return;
    }
    try {
      const list = await listPlans(projectId);
      if (mine === latest.current) setPlans(list);
    } catch {
      if (mine === latest.current) setPlans([]);
    } finally {
      if (mine === latest.current) setLoaded(true);
    }
  }, [projectId]);

  useEffect(() => {
    setPlans([]);
    setLoaded(false);
    void load();
    return onChange("plans", () => void load());
  }, [load]);

  return { plans, loaded };
}
