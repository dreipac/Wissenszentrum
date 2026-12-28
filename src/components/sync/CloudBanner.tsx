import { AlertTriangle, Copy, X } from "lucide-react";
import { useDialogs } from "../../lib/dialogs";
import { useCloud } from "../../lib/useCloud";
import "./Sync.css";

/** Meldungen zum Abgleich über den Server: Konfliktkopien und abgelaufene Anmeldung. */
export function CloudBanner() {
  const { status, copies, dismissCopies } = useCloud();
  const { openSettings } = useDialogs();
  return (
    <div className="sync-banners cloud-banners" aria-live="polite">
      {copies > 0 && (
        <div className="sync-banner warn" role="status">
          <Copy size={15} />
          <span>
            {copies === 1 ? "Ein anderer Rechner hat dasselbe geändert." : `${copies} Einträge wurden auf einem anderen Rechner ebenfalls geändert.`} Deine Fassung liegt als Kopie „… (Konflikt vom …)“ daneben.
          </span>
          <button type="button" className="icon-btn" aria-label="Hinweis schließen" onClick={dismissCopies}>
            <X size={14} />
          </button>
        </div>
      )}
      {status?.needsLogin && (
        <div className="sync-banner warn" role="alert">
          <AlertTriangle size={15} />
          <span>Die Anmeldung für den Abgleich ist abgelaufen.</span>
          <button type="button" className="sync-banner-btn" onClick={() => openSettings("cloud")}>
            Neu anmelden
          </button>
        </div>
      )}
    </div>
  );
}
