# Release-Anleitung

Ein Release entsteht aus einem Git-Tag. GitHub Actions baut den Installer, signiert das Update und legt ein Release als **Entwurf** an. Die App auf den Rechnern der Nutzer findet das Update danach selbst.

## Einmalig einrichten

### 1. Secrets für die Update-Signatur (Pflicht)

Updates sind mit einem eigenen Schlüsselpaar signiert. Die App prüft die Signatur mit dem öffentlichen Schlüssel aus `src-tauri/tauri.conf.json` (`plugins.updater.pubkey`). Ein Update ohne passende Signatur lehnt sie ab.

Der private Schlüssel liegt **nicht** im Repo. Er wurde mit `npx tauri signer generate` erzeugt und liegt auf dem Entwicklungsrechner:

| Datei | Inhalt |
|---|---|
| `~/.tauri/wissenszentrum.key` | privater Schlüssel |
| `~/.tauri/wissenszentrum.key.password.txt` | Passwort dazu |
| `~/.tauri/wissenszentrum.key.pub` | öffentlicher Schlüssel (steht schon in `tauri.conf.json`) |

Auf GitHub unter *Settings → Secrets and variables → Actions* zwei Secrets anlegen:

| Secret | Wert |
|---|---|
| `TAURI_SIGNING_PRIVATE_KEY` | kompletter Inhalt von `wissenszentrum.key` |
| `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | Inhalt von `wissenszentrum.key.password.txt` |

> **Den privaten Schlüssel sichern** (Passwortmanager, zweiter Datenträger). Geht er verloren, kann keine installierte App mehr aktualisiert werden: alle Nutzer müssten einmal von Hand neu installieren. Wird er öffentlich, muss er ersetzt werden (neues Paar erzeugen, `pubkey` ändern, neue Version von Hand verteilen).

### 2. Secrets für den Zugang zu Supabase (Pflicht für den Abgleich)

Die Adresse und der publishable key des Supabase-Projekts stehen nicht im Quelltext. Der Release-Workflow reicht sie beim Bauen an die App weiter (`src-tauri/build.rs` bettet sie ein).

| Secret | Wert |
|---|---|
| `SUPABASE_URL` | Project URL, `https://<projekt-ref>.supabase.co` |
| `SUPABASE_PUBLISHABLE_KEY` | publishable key (früher „anon key“), *Supabase → Project Settings → API* |

Anlegen per CLI (der Wert kommt über die Standardeingabe, nicht über die Befehlszeile):

```bash
printf %s "https://<projekt-ref>.supabase.co" | gh secret set SUPABASE_URL
printf %s "sb_publishable_…" | gh secret set SUPABASE_PUBLISHABLE_KEY
```

Beide Werte sind öffentlich gedacht (Schutz bieten Anmeldung und Zugriffsregeln des Projekts), gehören aber nicht in den Code. Ein Build ohne sie läuft, hat aber keinen Abgleich. **Nie** als Secret oder in die App: der `secret`-/`service_role`-Schlüssel und das Datenbank-Passwort. Für lokale Builds: `.env.example` nach `.env.local` kopieren (steht in `.gitignore`).

### 3. Windows-Code-Signing (empfohlen, optional)

Ohne Zertifikat zeigt Windows SmartScreen beim Installieren „Unbekannter Herausgeber“. Der Release läuft trotzdem durch, der Installer ist dann nur nicht signiert. Das Zertifikat selbst kostet Geld und muss von dir beschafft werden (Standard-/EV-Code-Signing-Zertifikat einer Zertifizierungsstelle; Azure Trusted Signing braucht eine andere Einrichtung als hier beschrieben).

Mit einem `.pfx`-Zertifikat zwei weitere Secrets anlegen:

| Secret | Wert |
|---|---|
| `WINDOWS_CERTIFICATE` | Inhalt der `.pfx` als Base64: `[Convert]::ToBase64String([IO.File]::ReadAllBytes("zertifikat.pfx"))` |
| `WINDOWS_CERTIFICATE_PASSWORD` | Passwort der `.pfx` |

Der Workflow importiert das Zertifikat selbst und signiert Installer und Programm.

## Ein Release mit einem Befehl

Auf `main`, ohne offene Änderungen:

```bash
npm run release minor          # patch, minor, major oder eine Version wie 1.5.0
npm run release -- minor --dry-run   # zeigt nur, was passieren würde
```

Das Skript (`scripts/release.mjs`) prüft zuerst alles: Branch `main`, keine offenen Änderungen, Stand von GitHub, freier Tag. Es zeigt den Plan samt Changelog-Eintrag und fragt nach. Dann baut es das Frontend, testet das Backend, setzt die Version überall, ergänzt den Changelog, committet, setzt den Tag `v<version>` und pusht `main` und den Tag gemeinsam.

Gibt es für die Version noch keinen Changelog-Eintrag, entsteht einer aus den Commit-Titeln seit dem letzten Release. Soll er besser formuliert sein, trage ihn vorher in `CHANGELOG.md` unter `## <version>` ein und committe ihn, dann übernimmt das Skript ihn unverändert.

Optionen: `--dry-run` (nichts verändern), `--yes` (ohne Rückfrage), `--skip-checks` (Build und Tests überspringen, die CI testet vor dem Bauen trotzdem). Danach weiter bei Schritt 4 unten: Der Workflow baut, das Release erscheint als Entwurf, du prüfst und veröffentlichst es.

## Ein Release von Hand veröffentlichen

1. Version erhöhen (setzt `package.json`, `package-lock.json`, `Cargo.toml` und `Cargo.lock` gemeinsam; `tauri.conf.json` liest sie aus `package.json`):
   ```bash
   npm run version:set 1.4.0
   ```
2. `CHANGELOG.md` ergänzen.
3. Committen und den Tag setzen und pushen:
   ```bash
   git commit -am "Version 1.4.0"
   git tag v1.4.0
   git push origin main v1.4.0
   ```
4. Der Workflow **Release** prüft, ob Tag und Version übereinstimmen, testet das Backend, baut den Installer und lädt hoch. Der Windows-Lauf kommt zuerst, danach läuft der Linux-Lauf (`needs: release`, damit nicht beide gleichzeitig den Entwurf anlegen):
   - `Wissenszentrum_1.4.0_x64-setup.exe` und `…-setup.exe.sig` (Windows-Installer und Signatur des Updates)
   - `Wissenszentrum_1.4.0_amd64.AppImage` und `….AppImage.sig` (Linux)
   - `latest.json` (Beschreibung, die der Updater abruft; enthält beide Plattformen)
5. Das Release erscheint auf GitHub als **Entwurf**. Den Installer herunterladen, auf einem sauberen Windows-Konto installieren und kurz ausprobieren. Danach *Publish release*.

Der Installer aus dem Release funktioniert auch ohne Updater: Wer die automatische Suche ausgeschaltet hat oder offline arbeitet, lädt ihn von der Release-Seite und startet ihn über die bestehende Installation hinweg (gleiche Kennung, die Daten bleiben erhalten).

Erst mit dem Veröffentlichen sehen installierte Apps das Update, denn der Updater liest `https://github.com/dreipac/Wissenszentrum/releases/latest/download/latest.json` und das gilt nur für veröffentlichte Releases.

## Linux (AppImage)

Das AppImage ist eine einzelne Datei, die auf den meisten Distributionen läuft (auch Arch). Die App aktualisiert sich selbst: Sie ersetzt die Datei, aus der sie gestartet wurde.

Installieren (einmal):

```bash
sudo pacman -S fuse2            # Arch; andere Distributionen: libfuse2
chmod +x Wissenszentrum_*_amd64.AppImage
./Wissenszentrum_*_amd64.AppImage
```

- Die Datei an einen festen Ort legen (z. B. `~/Anwendungen/`), denn dort ersetzt sich die App beim Update selbst. Ein Eintrag im Anwendungsmenü entsteht nicht von selbst (`.desktop`-Datei von Hand oder AppImageLauncher).
- Zeigt das Fenster nichts oder stürzt es ab (kommt auf Arch mit neuer Grafikbibliothek vor), mit `WEBKIT_DISABLE_DMABUF_RENDERER=1 ./Wissenszentrum_….AppImage` starten.
- Gebaut wird auf Ubuntu 22.04 (`libwebkit2gtk-4.1`). Die Prüfung `check-linux` in `ci.yml` testet bei jedem Pull Request auch unter Linux.
- Protokoll: `~/.local/share/com.armin.wissenszentrum/logs`, die Anmeldung der Cloud liegt als Datei `cloud-session.json` (nur für dich lesbar) im Datenordner der App.

## Vor jedem Release prüfen

- [ ] Auf einer **Kopie echter Daten** von der letzten veröffentlichten Version auf die neue aktualisieren. Prüfen, dass alles da ist und neben der Datenbank eine Datei `…vor-update-v<N>.db` liegt, falls das Schema geändert wurde.
- [ ] Sicherung speichern und wiederherstellen (Einstellungen → Daten).
- [ ] *Einstellungen → Info → Nach Updates suchen* von der **vorigen** Version aus: Das Update wird gefunden, geladen und installiert.
- [ ] Installation auf einem Windows-Konto ohne die Entwicklungswerkzeuge (WebView2 wird bei Bedarf vom Installer nachgeladen).
- [ ] Das AppImage herunterladen, starten und von der **vorigen** Version aus „Nach Updates suchen“ prüfen (Linux).

## Neue Migration (Schema ändern)

Neue Einträge kommen ans Ende von `MIGRATIONS` in `src-tauri/src/db.rs`, bestehende werden nie geändert. Beim Start sichert die App eine ältere Datenbank automatisch neben der Datei, bevor sie migriert. Ein Test dazu steht in `profile.rs` (`start_after_app_update_backs_up_before_migrating`).

## Fehlersuche

- **Protokoll:** *Einstellungen → Info → Protokoll → Ordner öffnen* (Datei `wissenszentrum.log`, `%LOCALAPPDATA%\com.armin.wissenszentrum\logs`). Abstürze stehen dort mit Ort im Code.
- **Update wird nicht gefunden:** Ist das Release veröffentlicht (kein Entwurf)? Gehört `latest.json` zum Release? Steht in `latest.json` eine höhere Version als die installierte?
- **„Signatur ungültig“:** Release wurde mit einem anderen privaten Schlüssel signiert als dem, zu dem `pubkey` in `tauri.conf.json` gehört.
