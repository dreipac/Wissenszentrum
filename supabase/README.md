# Supabase für den Abgleich

Supabase ist die einzige Wahrheit. Jeder Rechner arbeitet lokal mit seiner SQLite-Datei (auch ohne Internet) und gleicht Zeile für Zeile mit Supabase ab. Dieser Ordner ist der Server-Teil und die Quelle für das Schema. Der Client in der App (Warteschlange, Senden, Holen) kommt in Schritt 2.

| Datei | Inhalt |
|---|---|
| `migrations/…000100_sync_core.sql` | Geräte, Nummernzähler, Hilfsfunktionen, Trigger für Fassung und Nummer |
| `migrations/…000200_app_tables.sql` | Die Tabellen der App (Aufgaben, Termine, Notizen, Dokumentation, Diagramme, Assistent, Einstellungen), Zugriffsregeln |
| `migrations/…000300_sync_functions.sql` | `sync_push` (abliefern) und `sync_pull` (holen) |
| `migrations/…000400_storage.sql` | privater Bucket `sync-files` für Bilder und Anhänge |
| `config.jsonc` | Einstellungen des Supabase-CLI (Registrierung ausgeschaltet) |
| `tests/` | Test gegen ein Postgres im Arbeitsspeicher: `npm run test:db` |

## Schema weiterentwickeln

- **Nie eine Migration ändern**, die schon in Supabase angewendet wurde. Neue Änderung = neue Datei (`npx supabase migration new "name"`).
- Wenn die App eine **neue Tabelle** bekommt: in `sync_tables()` eintragen (neue Migration mit `create or replace function`), die Verwaltungsspalten übernehmen (siehe Kommentar in `…app_tables.sql`), und Trigger, Zugriffsregeln und Index wie im `do`-Block am Ende dieser Datei für die neue Tabelle anlegen.
- Wenn sich eine **Spalte** ändert: normale Migration (`alter table`). `sync_push` und `sync_pull` lesen die Spalten aus dem Katalog und brauchen keine Änderung.
- Danach immer `npm run test:db`.

Die Tabellen entsprechen der lokalen SQLite (`src-tauri/src/db.rs`), mit diesen Unterschieden: `id` ist eine UUID, Verweise sind UUIDs, Wahrheitswerte sind `boolean`, `diagrams` heißt lokal `strategies`, und es gibt die Verwaltungsspalten `user_id`, `sync_rev`, `sync_seq`, `sync_device`, `sync_at`, `deleted_at`. Nicht abgeglichen werden Zeilen mit `local_only`, die alten Tabellen `strategy_nodes` und `strategy_edges` und die Chats des Assistenten.

## Wie der Abgleich arbeitet

**Schreiben:** Jede Änderung auf einem Rechner landet in dessen Warteschlange. Sobald Internet da ist, schickt die App sie mit `sync_push` (ein Aufruf, bis 500 Änderungen). Direktes Schreiben von der App in die Tabellen ist verboten, gelesen werden nur die eigenen Zeilen (RLS). Das Schema ist mit seinen Spalten, Prüfungen und Verweisen im Dashboard sichtbar und bearbeitbar; auch dort geänderte Zeilen bekommen eine neue Nummer und kommen auf den Rechnern an.

**Holen:** `sync_pull(since, limit)` liefert alle Änderungen seit Nummer `since` über alle Tabellen, nach Nummer geordnet. Die Nummer vergibt der Server, die Uhr der Rechner spielt keine Rolle. Die App holt erst, wenn die Warteschlange leer ist, und überschreibt nie eine Zeile, die noch in der Warteschlange steht. Beim Holen kann sie mit etwas Überlappung beginnen (`next - 100`); Zeilen anzuwenden ist wiederholbar.

**Konflikte, nur wenn zwei Rechner dieselbe Zeile ändern:**

| Fall | Ergebnis |
|---|---|
| `base_rev` passt | Änderung wird übernommen |
| Zeile wurde woanders geändert, Änderung mit `merge` | nur die eigenen Spalten (`patch`) werden daraufgelegt: `merged` |
| Zeile wurde woanders geändert, ohne `merge` | `conflict`: der Server ändert nichts und liefert seinen Stand; die App behält diesen und legt die eigene Fassung als Kopie an |
| Löschen, aber woanders bearbeitet | `conflict` (Bearbeiten schlägt Löschen) |
| Bearbeiten einer woanders gelöschten Zeile | Zeile kommt zurück: `resurrected` |
| Dieselbe Änderung noch einmal (Antwort ging verloren) | `ok`, keine neue Fassung |
| Verweis auf eine Zeile, die der Server noch nicht kennt | diese Änderung: `error`; die übrigen gelten. Die App schickt Eltern vor Kindern und versucht es später erneut |

Geplante Zuordnung für Schritt 2: `merge` für Aufgaben, Zwischenschritte, Termine, Buckets, Pläne und Projekte (jede Spalte für sich); ohne `merge` mit Kopie bei Notizen, Seiten und Diagrammen (ein Text lässt sich nicht automatisch mischen).

Format von `sync_push` und `sync_pull`: siehe die Kommentare in `…000300_sync_functions.sql`. Wichtig: `full` enthält **alle** Spalten der App der Zeile.

## Was die App in Schritt 2 beachten muss

- **UUIDs statt lokaler IDs.** Die lokalen Zahlen-IDs bleiben. Jede synchronisierte Zeile bekommt zusätzlich eine UUID; Verweise zwischen Zeilen (`tasks.bucket_id`, `subtasks.task_id`, `doc_pages.parent_id`, …) werden beim Senden in UUIDs übersetzt und beim Holen zurück. Eltern vor Kindern senden (Fremdschlüssel). Zwei Zeilen, die sich gegenseitig brauchen (zwei Buckets, die aufeinander verweisen), schickt die App zuerst ohne den Verweis.
- **Verweise im Inhalt.** Seiten und Notizen enthalten `data-image-id="N"` und `data-file-id="N"`, Diagramme Seiten-IDs in `nodes[].link.id`. Diese Zahlen müssen beim Senden und Holen ebenso übersetzt werden. Dafür gibt es in `localonly.rs` schon `rewrite_attr` und `rewrite_diagram_links`.
- **Zeilen ohne eigene ID:** `assistant_project_files` (Schlüssel aus Projekt und Anhang) und `settings` (Schlüssel `key`) bekommen ihre UUID aus diesen Werten (UUID v5).
- **Dateien:** `doc_images.data` und `attachments.data` gehen nicht in die Tabelle, sondern als `sync-files/<user_id>/<sha256>` in den Storage. In der Zeile stehen `sha256` und Größe.
- **Booleans:** lokal 0 und 1, im JSON für den Server `true` und `false`.
- **Einstellungen:** nur die, die für alle Rechner gelten (zum Beispiel der Name im Profil), nicht rechnerbezogene wie der Pfad zu Claude Code.

## Der Client in der App (Stand)

| Datei | Aufgabe |
|---|---|
| `src-tauri/src/track.rs` | Trigger auf allen abgeglichenen Tabellen füllen `sync_dirty` (Warteschlange) und `sync_map` (lokale Nummer ⇄ UUID). Quelle der Tabellenliste; `sql/027_sync_tracking.sql` wird daraus erzeugt (`UPDATE_SYNC_SQL=1 cargo test sync_sql_file`). |
| `src-tauri/src/wire.rs` | Zeilenformat: Nummern ⇄ UUIDs (Verweise, `data-image-id`, `data-file-id`, Diagramm-Links), 0/1 ⇄ Boolean, Dateien als `sha256`. Was lokal bleibt (`local_only` samt Vererbung, rechnerbezogene Einstellungen). |
| `src-tauri/src/syncer.rs` | Holen, Senden, Konfliktregeln (siehe oben). Spricht über das Trait `Remote`, getestet gegen einen Nachbau des Servers. |
| `src-tauri/src/cloud.rs` | `Http`: Anmeldung (E-Mail und Passwort, nur das Erneuerungs-Token wird abgelegt), `sync_push`, `sync_pull`, Storage. Adresse und Schlüssel kommen aus der Build-Umgebung. |

Reihenfolge eines Abgleichs: **erst holen, dann senden**, bis nichts mehr passiert. Beim Holen bleiben Zeilen mit offener lokaler Änderung unangetastet, und eine Zeile, unter der noch Ungesendetes hängt (neue Unteraufgabe), wird nicht gelöscht, wenn ein anderer Rechner sie gelöscht hat. Bekannte Grenze: Hat ein anderer Rechner eine Zeile gelöscht, während dieser schon Unterzeilen dazu gesendet hatte, verschwinden sie hier mit.

**Oberfläche (Einstellungen → Cloud):** Anmelden mit E-Mail und Passwort (`cloudcmd.rs`, Ablage des Erneuerungs-Tokens in `tokens.rs`: Schlüsselverwaltung von Windows/macOS, sonst eine Datei nur für den Nutzer lesbar). Beim ersten Verbinden fragt die App, wenn auf dem Server und hier schon Daten liegen: „Stand des Servers übernehmen“ (sichert vorher nach `sicherungen/`, ersetzt die lokalen Daten, nichts doppelt) oder „Zusammenführen“. Eine Datenbank merkt sich ihr Konto und lässt sich nicht mit einem anderen verbinden. Abgeglichen wird beim Start, jede Minute, beim Zurückkehren ins Fenster, kurz nach eigenen Änderungen und beim Schließen (höchstens 8 Sekunden). Konfliktkopien meldet ein Hinweis über dem Inhalt.

Der frühere Abgleich über einen Ordner (OneDrive) ist entfernt. Wer ihn noch eingeschaltet hatte, bemerkt es nur daran, dass die Einstellung verschwunden ist; die Daten bleiben unberührt.

## Einrichtung und Hochladen

Nötig ist ein Supabase-Projekt und dass das CLI (steckt als Entwicklungsabhängigkeit im Projekt) bei dir angemeldet ist.

1. Projekt anlegen (supabase.com → New project, Region in der EU). Das Datenbank-Passwort gehört nicht in die App und nicht in dieses Repository.
2. Einmal anmelden: `npx supabase login` (öffnet den Browser; der Zugriffsschlüssel bleibt auf deinem Rechner).
3. Projekt verknüpfen: `npx supabase link --project-ref <ref>`. Die Ref steht in der Projekt-URL (`https://<ref>.supabase.co`).
4. Hochladen: erst `npx supabase db push --remote=<ref> --dry-run` (zeigt, was passiert, ändert nichts), dann mit Zustimmung `npx supabase db push --remote=<ref> --yes`. Danach `npx supabase migration list --remote=<ref>`: lokal und remote müssen übereinstimmen.
5. Im Dashboard unter *Authentication → Users* dein Konto anlegen (E-Mail und Passwort, mindestens 12 Zeichen). Die Registrierung ist in `config.jsonc` ausgeschaltet; im Dashboard bei *Sign In / Providers* dasselbe prüfen („Allow new users to sign up“ aus).
6. Aus *Project Settings → API* die **Project URL** und den **anon public key** für die App notieren. Beide sind nicht geheim. Nie in die App oder ins Repository gehören der `service_role`-Schlüssel und das Datenbank-Passwort.

Das CLI verlangt bei jeder Änderung am gehosteten Projekt eine ausdrückliche Zustimmung (`--yes`). Das ist Absicht und gilt auch, wenn ein Assistent die Befehle ausführt.

## Zugangsdaten in der App

Project URL und publishable key stehen **nicht im Quelltext**:

- **Lokal** (`npm run tauri dev`, `cargo test`): `.env.example` nach `.env.local` kopieren und die zwei Werte eintragen. Die Datei steht in `.gitignore`. Alternativ die Umgebungsvariablen `WZ_SUPABASE_URL` und `WZ_SUPABASE_KEY` setzen.
- **Releases:** GitHub-Secrets `SUPABASE_URL` und `SUPABASE_PUBLISHABLE_KEY`, angelegt per `gh secret set` (siehe `docs/RELEASE.md`). Der Workflow `release.yml` gibt sie beim Bauen weiter.
- `src-tauri/build.rs` liest sie beim Bauen (Umgebung vor `.env.local`) und bettet sie in das Programm ein; `src-tauri/src/cloud.rs` stellt sie bereit. Ohne die Werte läuft die App lokal, nur ohne Abgleich.

Die Werte sind öffentlich gedacht, stecken also zwangsläufig im fertigen Programm. Schutz bieten Anmeldung, abgeschaltete Registrierung und Zugriffsregeln. Der `secret`-/`service_role`-Schlüssel und das Datenbank-Passwort kommen nie in die App, nie in `.env.local` und nie in ein Secret.

## Sicherung

Auf dem kostenlosen Tarif gibt es voraussichtlich keine Sicherung durch Supabase und Projekte werden nach längerer Inaktivität pausiert. Bitte vor dem Umstieg auf der Preisseite prüfen. Bis dahin gilt: Jeder Rechner hält nach dem ersten Holen eine vollständige Kopie, und die App kann jederzeit eine Sicherungsdatei schreiben (*Einstellungen → Daten*).

## Test

```bash
npm run test:db
```

Spielt alle Migrationen und `tests/sync.test.sql` in ein Postgres im Arbeitsspeicher (PGlite) ein. Supabase selbst (Anmeldung, Storage) wird in `tests/00_stubs.sql` nur nachgebaut: Das prüft die Logik, die Zugriffsregeln und die Funktionen, ersetzt aber keinen Versuch mit dem echten Projekt.

```bash
npm run test:contract
```

Der Vertrag zwischen App und Server: Die App erzeugt aus einem Beispieldatensatz die Änderungen, die sie wirklich senden würde; sie gehen durch das echte `sync_push` in PGlite, und die Antwort von `sync_pull` spielt die App wieder in eine frische Datenbank ein. Das fängt Abweichungen bei Spaltennamen und -typen zwischen `db.rs` und den Migrationen. Braucht Rust (das erste Mal wird kompiliert).
