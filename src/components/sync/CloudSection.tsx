import { useEffect, useState } from "react";
import { RefreshCw } from "lucide-react";
import { Button } from "../ui/Button";
import { SecondaryButton } from "../ui/SecondaryButton";
import { ConfirmDialog } from "../ui/ConfirmDialog";
import { cloudInspect } from "../../lib/api/cloud";
import { cloudLabel as label, cloudTone, type CloudInspect, type CloudStatus } from "../../lib/cloud";
import { formatNoteTime } from "../../lib/notes";
import { useCloud } from "../../lib/useCloud";
import "./Sync.css";

const tone = (s: CloudStatus): "ok" | "pending" | "problem" => (cloudTone(s) === "none" ? "ok" : (cloudTone(s) as "ok" | "pending" | "problem"));

/** Anmeldung und Abgleich über den Server (Supabase). */
export function CloudSection() {
  const { status, busy, error, login, logout, connect, syncNow, refresh } = useCloud();
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [inspect, setInspect] = useState<CloudInspect | null>(null);
  const [inspectError, setInspectError] = useState<string | null>(null);
  const [confirmReplace, setConfirmReplace] = useState(false);
  const [confirmOut, setConfirmOut] = useState(false);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const needsConnect = !!status?.needsConnect;

  // Vor dem ersten Verbinden schauen, was auf dem Server und hier liegt
  useEffect(() => {
    if (!needsConnect) return;
    setInspect(null);
    setInspectError(null);
    cloudInspect().then(setInspect, (e) => setInspectError(String(e)));
  }, [needsConnect]);

  // Gibt es nichts zu entscheiden, wird gleich verbunden
  useEffect(() => {
    if (needsConnect && inspect && !busy && !(inspect.serverRows > 0 && inspect.localRows > 0)) void connect("merge");
  }, [needsConnect, inspect, busy, connect]);

  if (!status) return null;

  if (!status.available) {
    return (
      <section className="sync-section bare">
        <p className="sync-lead">Diese Version der App wurde ohne Zugang zu einem Server gebaut. Der Abgleich über den Server ist hier nicht möglich.</p>
      </section>
    );
  }

  return (
    <section className="sync-section bare" aria-label="Abgleich über den Server">
      {!status.signedIn ? (
        <form
          className="cloud-form"
          onSubmit={(e) => {
            e.preventDefault();
            void login(email, password).then((ok) => ok && setPassword(""));
          }}
        >
          <p className="sync-lead">
            Alle Daten liegen auf dem Server und auf jedem deiner Rechner. Du arbeitest immer lokal, auch ohne Internet; sobald eine Verbindung da ist, gleicht die App ab. Neue Änderungen anderer Rechner
            überschreiben nie, was du hier noch nicht gesendet hast.
          </p>
          {status.needsLogin && <p className="field-error">Die Anmeldung ist abgelaufen. Bitte melde dich neu an.</p>}
          <div className="field">
            <label htmlFor="cloud-email">E-Mail</label>
            <input id="cloud-email" className="field-control" type="email" autoComplete="username" value={email} onChange={(e) => setEmail(e.target.value)} />
          </div>
          <div className="field">
            <label htmlFor="cloud-password">Passwort</label>
            <input id="cloud-password" className="field-control" type="password" autoComplete="current-password" value={password} onChange={(e) => setPassword(e.target.value)} />
            <span className="field-hint">Das Passwort wird nicht gespeichert, nur eine Anmeldung, die nach einiger Zeit erneuert wird.</span>
          </div>
          <div className="sync-actions">
            <Button className="sm" type="submit" disabled={busy || !email.trim() || !password}>
              {busy ? "Wird angemeldet …" : "Anmelden"}
            </Button>
          </div>
        </form>
      ) : needsConnect ? (
        <>
          <p className="sync-lead">
            Angemeldet als <strong>{status.email}</strong>.
          </p>
          {inspectError && <p className="field-error">{inspectError}</p>}
          {!inspect && !inspectError && <p className="field-hint">Der Server wird gelesen …</p>}
          {inspect && inspect.serverRows > 0 && inspect.localRows > 0 && (
            <>
              <p className="sync-lead">
                Auf dem Server liegen schon <strong>{inspect.serverRows}</strong> Einträge, und dieser Rechner hat <strong>{inspect.localRows}</strong>. Wenn es derselbe Stand ist (zum Beispiel vom alten Abgleich über einen
                Ordner), nimm den Stand des Servers, sonst erscheinen gleiche Einträge doppelt. Sind die Daten hier neuer oder zusätzlich, führe beides zusammen.
              </p>
              {inspect.localRows > inspect.serverRows && (
                <p className="field-error">
                  Dieser Rechner hat mehr Einträge als der Server. Beim Übernehmen des Servers gingen die zusätzlichen verloren (die Sicherung bliebe).
                </p>
              )}
              <div className="sync-actions">
                {inspect.localRows > inspect.serverRows ? (
                  <>
                    <Button className="sm" disabled={busy} onClick={() => void connect("merge")}>
                      Beides zusammenführen
                    </Button>
                    <SecondaryButton className="sm" disabled={busy} onClick={() => setConfirmReplace(true)}>
                      Stand des Servers übernehmen
                    </SecondaryButton>
                  </>
                ) : (
                  <>
                    <Button className="sm" disabled={busy} onClick={() => setConfirmReplace(true)}>
                      Stand des Servers übernehmen
                    </Button>
                    <SecondaryButton className="sm" disabled={busy} onClick={() => void connect("merge")}>
                      Beides zusammenführen
                    </SecondaryButton>
                  </>
                )}
              </div>
              <p className="field-hint sync-note">
                „Übernehmen“ ersetzt die Daten hier durch die des Servers. Vorher legt die App eine Sicherung im Datenordner ab (Ordner „sicherungen“). Einträge, die nur auf diesem Rechner bleiben sollen, bleiben.
              </p>
            </>
          )}
        </>
      ) : (
        <>
          <div className={`sync-state ${tone(status)}`}>
            <span className="sync-dot" aria-hidden />
            <strong>{label(status)}</strong>
          </div>
          {status.error && !status.offline && <p className="field-error sync-message">{status.error}</p>}
          {status.offline && <p className="field-hint">Ohne Verbindung arbeitest du wie gewohnt weiter. Die Änderungen werden gesendet, sobald der Server wieder erreichbar ist.</p>}
          {status.report?.errors.map((e) => (
            <p key={e} className="field-error sync-message">
              {e}
            </p>
          ))}
          <dl className="sync-facts">
            <div>
              <dt>Konto</dt>
              <dd>{status.email}</dd>
            </div>
            <div>
              <dt>Letzter Abgleich</dt>
              <dd>{status.lastSyncedAt ? formatNoteTime(status.lastSyncedAt) : "noch nie"}</dd>
            </div>
            {(status.localPages > 0 || status.localDiagrams > 0) && (
              <div>
                <dt>Nur auf diesem Rechner</dt>
                <dd>
                  {[status.localPages > 0 && `${status.localPages} ${status.localPages === 1 ? "Seite oder Ordner" : "Seiten und Ordner"}`, status.localDiagrams > 0 && `${status.localDiagrams} ${status.localDiagrams === 1 ? "Diagramm" : "Diagramme"}`]
                    .filter(Boolean)
                    .join(", ")}
                </dd>
              </div>
            )}
            <div>
              <dt>Anmeldung gespeichert</dt>
              <dd>{status.tokenPlace === "keychain" ? "in der Schlüsselverwaltung des Systems" : "in einer Datei im Datenordner der App"}</dd>
            </div>
          </dl>
          <div className="sync-actions">
            <SecondaryButton className="sm" disabled={busy || status.syncing} onClick={() => void syncNow()}>
              <RefreshCw size={14} className={busy || status.syncing ? "spin" : ""} />
              Jetzt abgleichen
            </SecondaryButton>
            <SecondaryButton className="sm danger" disabled={busy} onClick={() => setConfirmOut(true)}>
              Abmelden
            </SecondaryButton>
          </div>
        </>
      )}

      {error && <p className="field-error">{error}</p>}

      {confirmReplace && (
        <ConfirmDialog
          title="Stand des Servers übernehmen?"
          message="Die Daten auf diesem Rechner werden durch die des Servers ersetzt. Vorher legt die App eine Sicherung im Ordner „sicherungen“ im Datenordner ab. Einträge, die nur hier bleiben sollen, bleiben erhalten."
          confirmLabel="Übernehmen"
          busy={busy}
          onConfirm={() => {
            setConfirmReplace(false);
            void connect("replace");
          }}
          onCancel={() => setConfirmReplace(false)}
        />
      )}
      {confirmOut && (
        <ConfirmDialog
          title="Abmelden?"
          message={
            status.pending > 0
              ? `Noch ${status.pending} ${status.pending === 1 ? "Änderung wartet" : "Änderungen warten"} auf das Senden. Sie bleiben auf diesem Rechner und werden nach dem nächsten Anmelden gesendet. Deine Daten hier bleiben unverändert.`
              : "Dieser Rechner gleicht danach nicht mehr ab. Deine Daten hier bleiben unverändert."
          }
          confirmLabel="Abmelden"
          busy={busy}
          onConfirm={() => {
            setConfirmOut(false);
            void logout();
          }}
          onCancel={() => setConfirmOut(false)}
        />
      )}
    </section>
  );
}
