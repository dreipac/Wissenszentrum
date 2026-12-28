//! Sicherungen: Datenbank in eine Datei schreiben, aus einer Datei zurückspielen.
//!
//! Vor dem Überschreiben des lokalen Stands (Zurückspielen einer Sicherung, Umstellen auf den Stand des Servers) legt die App
//! eine Kopie im lokalen Datenordner ab (`sicherungen/`); die letzten zehn je Art bleiben.

use crate::db;
use rusqlite::{backup::Backup, Connection, OpenFlags};
use std::path::Path;
use std::time::Duration;

const KEEP_BACKUPS: usize = 10;

fn db_err(e: rusqlite::Error) -> String {
    e.to_string()
}

/// Zeitstempel für Dateinamen, `YYYYMMDD-HHMMSS` (UTC)
pub(crate) fn stamp(conn: &Connection) -> Result<String, String> {
    conn.query_row("SELECT strftime('%Y%m%d-%H%M%S', 'now')", [], |r| r.get(0)).map_err(db_err)
}

/// Entfernt die ältesten Sicherungen mit diesem Namensanfang, es bleiben die neuesten `KEEP_BACKUPS`.
pub(crate) fn prune_backups(dir: &Path, prefix: &str) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let mut names: Vec<String> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with(prefix) && n.ends_with(".db"))
        .collect();
    names.sort();
    while names.len() > KEEP_BACKUPS {
        let _ = std::fs::remove_file(dir.join(names.remove(0)));
    }
}

/// Schreibt einen in sich stimmigen Stand der Datenbank nach `target`. Eine vorhandene Datei dort wird ersetzt.
pub(crate) fn vacuum_into(conn: &Connection, target: &Path) -> Result<(), String> {
    let _ = std::fs::remove_file(target);
    conn.execute("VACUUM INTO ?1", [target.to_string_lossy().as_ref()]).map_err(db_err)?;
    Ok(())
}

pub(crate) fn export_snapshot(conn: &Connection, target: &Path) -> Result<(), String> {
    vacuum_into(conn, target)
}

/// Ersetzt den Inhalt der Datenbank durch eine Datenbankdatei. Die Datei muss eine Datenbank des Wissenszentrums sein (nicht
/// beschädigt, nicht neuer als diese App); der lokale Stand wird vorher gesichert. `what` benennt die Quelle in Fehlermeldungen,
/// `backup_prefix` den Namen der Sicherung. Alles wird ersetzt, auch Einträge, die nicht synchronisiert werden.
pub(crate) fn restore_file(conn: &mut Connection, backup_dir: &Path, copy: &Path, what: &str, backup_prefix: &str) -> Result<(), String> {
    let src = Connection::open_with_flags(copy, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(|_| format!("{what} ist keine Datenbank des Wissenszentrums."))?;
    let check: String = src.query_row("PRAGMA quick_check", [], |r| r.get(0)).map_err(|_| format!("{what} ist beschädigt."))?;
    if check != "ok" {
        return Err(format!("{what} ist beschädigt."));
    }
    let version: i64 = src.query_row("PRAGMA user_version", [], |r| r.get(0)).map_err(db_err)?;
    if version as usize > db::MIGRATIONS.len() {
        return Err(format!("{what} stammt aus einer neueren Version des Wissenszentrums. Bitte aktualisiere zuerst die App."));
    }
    if version < 1 {
        return Err(format!("{what} ist keine Datenbank des Wissenszentrums."));
    }

    // Sicherung des lokalen Stands, bevor er überschrieben wird
    std::fs::create_dir_all(backup_dir).map_err(|e| format!("Der Sicherungsordner konnte nicht angelegt werden: {e}"))?;
    let backup = backup_dir.join(format!("{backup_prefix}{}.db", stamp(conn)?));
    vacuum_into(conn, &backup)?;
    prune_backups(backup_dir, backup_prefix);

    {
        let backup = Backup::new(&src, conn).map_err(db_err)?;
        backup.run_to_completion(128, Duration::from_millis(0), None).map_err(db_err)?;
    }
    // Ältere Stände auf das aktuelle Schema bringen
    db::init(conn).map_err(db_err)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let unique = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
            let path = std::env::temp_dir().join(format!("wz-sync-{name}-{}-{unique}", std::process::id()));
            std::fs::create_dir_all(&path).unwrap();
            TempDir(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn conn_in(dir: &Path) -> Connection {
        std::fs::create_dir_all(dir).unwrap();
        let conn = Connection::open(dir.join("db.sqlite")).unwrap();
        db::init(&conn).unwrap();
        conn
    }

    fn buckets(c: &Connection) -> Vec<String> {
        let mut stmt = c.prepare("SELECT name FROM buckets ORDER BY id").unwrap();
        stmt.query_map([], |r| r.get(0)).unwrap().map(|r| r.unwrap()).collect()
    }

    #[test]
    fn old_backups_are_pruned() {
        let tmp = TempDir::new("prune");
        for i in 0..14 {
            std::fs::write(tmp.0.join(format!("sicherung-vor-laden-2026010{i:02}.db")), "x").unwrap();
        }
        std::fs::write(tmp.0.join("andere-datei.db"), "x").unwrap();
        prune_backups(&tmp.0, "sicherung-vor-laden-");
        let left: Vec<String> = std::fs::read_dir(&tmp.0).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        assert_eq!(left.iter().filter(|n| n.starts_with("sicherung-vor-laden-")).count(), KEEP_BACKUPS);
        assert!(left.contains(&"andere-datei.db".to_string()), "fremde Dateien bleiben");
    }

    #[test]
    fn export_and_restore_replace_the_local_state() {
        let tmp = TempDir::new("export");
        let mut c = conn_in(&tmp.0.join("a"));
        let backups = tmp.0.join("a").join("backups");
        c.execute("INSERT INTO buckets (name) VALUES ('Alt')", []).unwrap();
        let file = tmp.0.join("sicherung.db");
        export_snapshot(&c, &file).unwrap();

        // Nach der Sicherung ändert sich etwas, dann wird zurückgespielt
        c.execute("INSERT INTO buckets (name) VALUES ('Neu')", []).unwrap();
        restore_file(&mut c, &backups, &file, "Die Datei", "sicherung-vor-wiederherstellen-").unwrap();
        assert_eq!(buckets(&c), ["Alt"]);
        let saved: Vec<String> = std::fs::read_dir(&backups).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        assert!(saved.iter().any(|n| n.starts_with("sicherung-vor-wiederherstellen-")), "bisheriger Stand wurde gesichert: {saved:?}");
    }

    #[test]
    fn restore_rejects_foreign_or_broken_files_without_touching_data() {
        let tmp = TempDir::new("restore-bad");
        let mut c = conn_in(&tmp.0.join("a"));
        let backups = tmp.0.join("a").join("backups");
        c.execute("INSERT INTO buckets (name) VALUES ('Bleibt')", []).unwrap();

        let text = tmp.0.join("text.db");
        std::fs::write(&text, "das ist keine Datenbank, nur Text, lang genug für einen Header ......................").unwrap();
        assert!(restore_file(&mut c, &backups, &text, "Die Datei", "x-").is_err());

        let foreign = tmp.0.join("fremd.db");
        Connection::open(&foreign).unwrap().execute_batch("CREATE TABLE t (a INTEGER);").unwrap();
        let err = restore_file(&mut c, &backups, &foreign, "Die Datei", "x-").unwrap_err();
        assert!(err.contains("keine Datenbank"), "{err}");

        let newer = tmp.0.join("neu.db");
        Connection::open(&newer).unwrap().pragma_update(None, "user_version", (db::MIGRATIONS.len() + 1) as i64).unwrap();
        let err = restore_file(&mut c, &backups, &newer, "Die Datei", "x-").unwrap_err();
        assert!(err.contains("neueren Version"), "{err}");

        assert_eq!(buckets(&c), ["Bleibt"], "lokale Daten sind unverändert");
    }

    #[test]
    fn restoring_a_backup_file_replaces_everything_including_local_entries() {
        let tmp = TempDir::new("local-restore");
        let mut c = conn_in(&tmp.0.join("a"));
        let backups = tmp.0.join("a").join("backups");
        c.execute("INSERT INTO doc_pages (title, local_only) VALUES ('Privat', 1)", []).unwrap();
        let file = tmp.0.join("sicherung.db");
        export_snapshot(&c, &file).unwrap();
        c.execute("INSERT INTO doc_pages (title, local_only) VALUES ('Später', 1)", []).unwrap();
        restore_file(&mut c, &backups, &file, "Die Datei", "sicherung-vor-wiederherstellen-").unwrap();
        let titles: Vec<String> = c.prepare("SELECT title FROM doc_pages").unwrap().query_map([], |r| r.get(0)).unwrap().map(|r| r.unwrap()).collect();
        assert_eq!(titles, ["Privat"], "so wie die Datei, ohne doppelte Einträge");
    }
}
