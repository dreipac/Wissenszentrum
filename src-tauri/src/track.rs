//! Änderungen für den Abgleich festhalten (Warteschlange).
//!
//! Der Abgleich mit Supabase geht Zeile für Zeile. Damit kein Schreibzugriff der App angepasst werden muss, merken
//! SQLite-Trigger auf allen abgeglichenen Tabellen jede Änderung selbst:
//!
//! - `sync_map`   je Zeile: Kennung auf dem Server (`uid`), bekannte Fassung (`rev`) und der Stand beim letzten Abgleich (`base`).
//!                Bleibt auch nach dem Löschen der Zeile stehen, bis der Server die Löschung kennt.
//! - `sync_dirty` Zeilen, die noch zu senden sind: `upsert` (neu oder geändert) oder `delete`. Pro Zeile ein Eintrag.
//! - `sync_state` einfache Werte (Zähler für das Holen, Geräte-ID).
//! - `sync_flag`  `applying = 1`, solange Geholtes eingespielt wird: Dann halten die Trigger nichts fest.
//!
//! Die Trigger sind eine Abkürzung, kein Beweis: Die Abgleich-Schicht gleicht vor dem Senden zusätzlich ab, ob jede Zeile
//! eine Zuordnung hat (zum Beispiel nach dem Zurückspielen einer Sicherung, die ohne diese Tabellen entstand).
//!
//! Die Trigger sind in `sql/027_sync_tracking.sql` abgelegt, erzeugt aus `TABLES_V27`. Bestehende Migrationen ändern sich
//! nie: Kommt später eine Tabelle dazu, entsteht eine neue Gruppe und eine neue Migration (Muster: `triggers_sql`).

#![allow(dead_code)] // Der Abgleich-Client (Schritt 2b) verwendet das meiste davon

use rusqlite::{params, Connection};

/// Wie eine Zeile erkannt wird
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyKind {
    /// Spalte `id` (fortlaufende Zahl); die Kennung für den Server wird zufällig vergeben
    Id,
    /// Schlüssel aus Spalten (zum Beispiel Einstellungs-Schlüssel); die Kennung wird aus ihnen berechnet (UUID v5),
    /// damit zwei Rechner dieselbe Zeile meinen
    Natural,
}

/// Eine abgeglichene Tabelle
#[derive(Debug, Clone, Copy)]
pub struct Table {
    /// Name in der lokalen SQLite-Datei
    pub local: &'static str,
    /// Name in Supabase
    pub server: &'static str,
    /// Spalten des Schlüssels (`id` oder die natürlichen Schlüsselspalten)
    pub key: &'static [&'static str],
    pub kind: KeyKind,
}

const fn by_id(local: &'static str, server: &'static str) -> Table {
    Table { local, server, key: &["id"], kind: KeyKind::Id }
}

/// Die Tabellen der ersten Fassung des Abgleichs (Migration 27). In der Reihenfolge, in der sie gesendet werden müssen:
/// Eltern vor Kindern.
pub const TABLES_V27: [Table; 14] = [
    by_id("buckets", "buckets"),
    by_id("events", "events"),
    by_id("tasks", "tasks"),
    by_id("subtasks", "subtasks"),
    by_id("notes", "notes"),
    by_id("doc_pages", "doc_pages"),
    by_id("doc_images", "doc_images"),
    by_id("attachments", "attachments"),
    by_id("strategies", "diagrams"),
    by_id("assistant_projects", "assistant_projects"),
    Table { local: "assistant_project_files", server: "assistant_project_files", key: &["project_id", "attachment_id"], kind: KeyKind::Natural },
    by_id("plans", "plans"),
    by_id("plan_steps", "plan_steps"),
    Table { local: "settings", server: "settings", key: &["key"], kind: KeyKind::Natural },
];

/// Alle abgeglichenen Tabellen
pub fn tables() -> &'static [Table] {
    &TABLES_V27
}

pub fn table(local: &str) -> Option<&'static Table> {
    tables().iter().find(|t| t.local == local)
}

/// Tabelle nach ihrem Namen auf dem Server
pub fn by_server(server: &str) -> Option<&'static Table> {
    tables().iter().find(|t| t.server == server)
}

// --- Trigger erzeugen -------------------------------------------------------------------------------------------------

/// Zufällige UUID (Version 4) als SQL-Ausdruck
pub const UUID_SQL: &str = "lower(hex(randomblob(4)) || '-' || hex(randomblob(2)) || '-4' || substr(hex(randomblob(2)), 2) || '-' || substr('89ab', abs(random()) % 4 + 1, 1) || substr(hex(randomblob(2)), 2) || '-' || hex(randomblob(6)))";

/// Der Schlüssel einer Zeile als Text (`row` ist `NEW`, `OLD` oder ein Tabellenname)
pub fn key_sql(t: &Table, row: &str) -> String {
    t.key.iter().map(|c| format!("CAST({row}.\"{c}\" AS TEXT)")).collect::<Vec<_>>().join(" || ':' || ")
}

fn uid_sql(t: &Table) -> &'static str {
    match t.kind {
        KeyKind::Id => UUID_SQL,
        KeyKind::Natural => "NULL",
    }
}

/// Trigger (einfügen, ändern, löschen) für die Tabellen.
///
/// Ohne Konfliktklauseln (`OR IGNORE`, `ON CONFLICT`): Hat die Anweisung, die den Trigger auslöst, selbst eine (zum Beispiel
/// ein Upsert), setzt sie sich in SQLite gegen die im Trigger durch. Darum `NOT EXISTS` und Löschen-dann-Einfügen.
pub fn triggers_sql(tables: &[Table]) -> String {
    const NOT_APPLYING: &str = "WHEN (SELECT applying FROM sync_flag) = 0";
    let mut out = String::new();
    for t in tables {
        let name = t.local;
        let (new, old) = (key_sql(t, "NEW"), key_sql(t, "OLD"));
        let uid = uid_sql(t);
        let map_new = format!(
            "  INSERT INTO sync_map (tbl, local_key, uid) SELECT '{name}', {new}, {uid}
    WHERE NOT EXISTS (SELECT 1 FROM sync_map WHERE tbl = '{name}' AND local_key = {new});
"
        );
        let dirty = |op: &str, key: &str| {
            format!(
                "  DELETE FROM sync_dirty WHERE tbl = '{name}' AND local_key = {key};
  INSERT INTO sync_dirty (tbl, local_key, op) VALUES ('{name}', {key}, '{op}');
"
            )
        };
        out += &format!(
            "CREATE TRIGGER sync_{name}_ins AFTER INSERT ON {name} {NOT_APPLYING}
BEGIN
{map_new}{}END;
",
            dirty("upsert", &new)
        );
        // Wechselt der Schlüssel (nur bei natürlichen Schlüsseln möglich), gilt die alte Zeile als gelöscht
        let renamed = match t.kind {
            KeyKind::Natural => format!(
                "  DELETE FROM sync_dirty WHERE tbl = '{name}' AND local_key = {old} AND {old} <> {new};
  INSERT INTO sync_dirty (tbl, local_key, op) SELECT '{name}', {old}, 'delete' WHERE {old} <> {new};
"
            ),
            KeyKind::Id => String::new(),
        };
        out += &format!(
            "CREATE TRIGGER sync_{name}_upd AFTER UPDATE ON {name} {NOT_APPLYING}
BEGIN
{renamed}{map_new}{}END;
CREATE TRIGGER sync_{name}_del AFTER DELETE ON {name} {NOT_APPLYING}
BEGIN
{}END;
",
            dirty("upsert", &new),
            dirty("delete", &old)
        );
    }
    out
}

/// Bestehende Zeilen erfassen: jede bekommt eine Zuordnung und gilt als noch nicht gesendet
pub fn backfill_sql(tables: &[Table]) -> String {
    let mut out = String::new();
    for t in tables {
        let (name, key, uid) = (t.local, key_sql(t, t.local), uid_sql(t));
        out += &format!(
            "INSERT OR IGNORE INTO sync_map (tbl, local_key, uid) SELECT '{name}', {key}, {uid} FROM {name};
INSERT INTO sync_dirty (tbl, local_key, op) SELECT '{name}', {key}, 'upsert' FROM {name} WHERE true
  ON CONFLICT (tbl, local_key) DO UPDATE SET op = 'upsert';
"
        );
    }
    out
}

const SCHEMA_SQL: &str = "CREATE TABLE sync_flag (applying INTEGER NOT NULL DEFAULT 0);
INSERT INTO sync_flag (applying) VALUES (0);
CREATE TABLE sync_map (
  tbl       TEXT NOT NULL,
  local_key TEXT NOT NULL,
  uid       TEXT,
  rev       INTEGER,
  base      TEXT,
  PRIMARY KEY (tbl, local_key)
);
CREATE UNIQUE INDEX idx_sync_map_uid ON sync_map (tbl, uid) WHERE uid IS NOT NULL;
CREATE TABLE sync_dirty (
  tbl       TEXT NOT NULL,
  local_key TEXT NOT NULL,
  op        TEXT NOT NULL CHECK (op IN ('upsert', 'delete')),
  PRIMARY KEY (tbl, local_key)
);
CREATE TABLE sync_state (
  key   TEXT PRIMARY KEY,
  value TEXT NOT NULL
);
";

/// Der Inhalt von `sql/027_sync_tracking.sql`
pub fn sql_v27() -> String {
    format!(
        "-- GENERIERT aus `track.rs` (TABLES_V27), nicht von Hand ändern. Neu erzeugen: UPDATE_SYNC_SQL=1 cargo test sync_sql_file\n\
         -- Warteschlange für den Abgleich mit Supabase (siehe Kopf von track.rs).\n{SCHEMA_SQL}{}{}",
        triggers_sql(&TABLES_V27),
        backfill_sql(&TABLES_V27)
    )
}

// --- Benutzen ---------------------------------------------------------------------------------------------------------

/// Führt `f` aus, während die Trigger nichts festhalten (für Geholtes, das nicht zurückgeschickt werden soll).
/// Danach ist der Schalter wieder aus, auch bei einem Fehler.
pub fn applying<T>(conn: &Connection, f: impl FnOnce(&Connection) -> Result<T, String>) -> Result<T, String> {
    conn.execute("UPDATE sync_flag SET applying = 1", []).map_err(|e| e.to_string())?;
    let result = f(conn);
    let reset = conn.execute("UPDATE sync_flag SET applying = 0", []).map_err(|e| e.to_string());
    let value = result?;
    reset?;
    Ok(value)
}

/// Eine Zeile, die noch zu senden ist
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dirty {
    pub tbl: String,
    pub local_key: String,
    pub delete: bool,
}

/// Alle noch zu sendenden Zeilen
pub fn pending(conn: &Connection) -> Result<Vec<Dirty>, String> {
    let mut stmt = conn.prepare("SELECT tbl, local_key, op FROM sync_dirty ORDER BY tbl, local_key").map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| Ok(Dirty { tbl: r.get(0)?, local_key: r.get(1)?, delete: r.get::<_, String>(2)? == "delete" }))
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<_, _>>().map_err(|e| e.to_string())
}

/// Anzahl der noch zu sendenden Zeilen („3 Änderungen warten“)
pub fn pending_count(conn: &Connection) -> Result<i64, String> {
    conn.query_row("SELECT COUNT(*) FROM sync_dirty", [], |r| r.get(0)).map_err(|e| e.to_string())
}

/// Die Kennung einer Zeile auf dem Server, falls sie schon eine hat
pub fn uid_of(conn: &Connection, tbl: &str, local_key: &str) -> Result<Option<String>, String> {
    use rusqlite::OptionalExtension;
    conn.query_row("SELECT uid FROM sync_map WHERE tbl = ?1 AND local_key = ?2", params![tbl, local_key], |r| r.get::<_, Option<String>>(0))
        .optional()
        .map(|v| v.flatten())
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;

    fn conn() -> Connection {
        let c = Connection::open_in_memory().unwrap();
        db::init(&c).unwrap();
        c
    }

    fn dirty(c: &Connection) -> Vec<(String, String, bool)> {
        pending(c).unwrap().into_iter().map(|d| (d.tbl, d.local_key, d.delete)).collect()
    }

    fn clear(c: &Connection) {
        c.execute("DELETE FROM sync_dirty", []).unwrap();
    }

    fn row(t: &str, k: &str, d: bool) -> (String, String, bool) {
        (t.to_string(), k.to_string(), d)
    }

    #[test]
    fn sync_sql_file_is_up_to_date() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/sql/027_sync_tracking.sql");
        let want = sql_v27();
        if std::env::var("UPDATE_SYNC_SQL").is_ok() {
            std::fs::write(path, &want).unwrap();
        }
        // Unter Windows macht Git beim Auschecken CRLF daraus; für SQL ist das gleichwertig
        let have = std::fs::read_to_string(path).unwrap_or_default().replace("\r\n", "\n");
        assert_eq!(have, want, "sql/027_sync_tracking.sql ist veraltet: mit UPDATE_SYNC_SQL=1 neu erzeugen");
    }

    #[test]
    fn every_table_exists_with_its_key_columns_and_has_three_triggers() {
        let c = conn();
        for t in tables() {
            let cols: Vec<String> = c
                .prepare(&format!("PRAGMA table_info(\"{}\")", t.local))
                .unwrap()
                .query_map([], |r| r.get::<_, String>(1))
                .unwrap()
                .collect::<Result<_, _>>()
                .unwrap();
            assert!(!cols.is_empty(), "Tabelle {} fehlt", t.local);
            for k in t.key {
                assert!(cols.contains(&k.to_string()), "{}: Schlüsselspalte {k} fehlt", t.local);
            }
            let n: i64 = c.query_row("SELECT COUNT(*) FROM sqlite_master WHERE type = 'trigger' AND tbl_name = ?1 AND name LIKE 'sync_%'", [t.local], |r| r.get(0)).unwrap();
            assert_eq!(n, 3, "{}: Trigger", t.local);
        }
        let all: i64 = c.query_row("SELECT COUNT(*) FROM sqlite_master WHERE type = 'trigger' AND name LIKE 'sync_%'", [], |r| r.get(0)).unwrap();
        assert_eq!(all as usize, tables().len() * 3, "keine Trigger an anderen Tabellen");
    }

    #[test]
    fn new_rows_get_a_uid_and_are_marked_for_sending() {
        let c = conn();
        c.execute("INSERT INTO buckets (name) VALUES ('Backlog')", []).unwrap();
        c.execute("INSERT INTO buckets (name) VALUES ('Fertig')", []).unwrap();
        assert_eq!(dirty(&c), vec![row("buckets", "1", false), row("buckets", "2", false)]);
        let a = uid_of(&c, "buckets", "1").unwrap().unwrap();
        let b = uid_of(&c, "buckets", "2").unwrap().unwrap();
        assert_ne!(a, b);
        for u in [&a, &b] {
            assert_eq!(u.len(), 36, "{u}");
            assert_eq!(u.as_bytes()[14], b'4', "Version 4: {u}");
            assert!(matches!(u.as_bytes()[19], b'8' | b'9' | b'a' | b'b'), "Variante: {u}");
            assert!(u.chars().all(|ch| ch == '-' || ch.is_ascii_hexdigit()) && !u.chars().any(|ch| ch.is_ascii_uppercase()), "{u}");
        }
        let rev: Option<i64> = c.query_row("SELECT rev FROM sync_map WHERE tbl = 'buckets' AND local_key = '1'", [], |r| r.get(0)).unwrap();
        assert_eq!(rev, None, "noch nie gesendet");
    }

    #[test]
    fn changes_and_deletes_are_marked_and_the_uid_survives_deletion() {
        let c = conn();
        c.execute("INSERT INTO notes (title) VALUES ('N')", []).unwrap();
        let uid = uid_of(&c, "notes", "1").unwrap().unwrap();
        clear(&c);

        c.execute("UPDATE notes SET title = 'Neu' WHERE id = 1", []).unwrap();
        assert_eq!(dirty(&c), vec![row("notes", "1", false)]);

        c.execute("DELETE FROM notes WHERE id = 1", []).unwrap();
        assert_eq!(dirty(&c), vec![row("notes", "1", true)], "ein Eintrag je Zeile, zuletzt gilt das Löschen");
        assert_eq!(uid_of(&c, "notes", "1").unwrap(), Some(uid), "die Zuordnung bleibt, bis der Server die Löschung kennt");

        c.execute("INSERT INTO notes (title) VALUES ('Andere')", []).unwrap();
        assert_ne!(uid_of(&c, "notes", "2").unwrap().unwrap(), uid_of(&c, "notes", "1").unwrap().unwrap(), "IDs werden nie wieder verwendet");
    }

    #[test]
    fn cascades_and_set_null_are_tracked() {
        let c = conn();
        c.execute("INSERT INTO buckets (name) VALUES ('B')", []).unwrap();
        c.execute("INSERT INTO tasks (bucket_id, title) VALUES (1, 'T')", []).unwrap();
        c.execute("INSERT INTO subtasks (task_id, title) VALUES (1, 'S1')", []).unwrap();
        c.execute("INSERT INTO subtasks (task_id, title) VALUES (1, 'S2')", []).unwrap();
        clear(&c);

        // Bucket löschen: die Aufgabe verliert ihren Bucket (SET NULL) und gilt als geändert
        c.execute("DELETE FROM buckets WHERE id = 1", []).unwrap();
        assert_eq!(dirty(&c), vec![row("buckets", "1", true), row("tasks", "1", false)]);
        clear(&c);

        // Aufgabe löschen: ihre Zwischenschritte verschwinden mit (CASCADE) und müssen einzeln als gelöscht gelten
        c.execute("DELETE FROM tasks WHERE id = 1", []).unwrap();
        assert_eq!(dirty(&c), vec![row("subtasks", "1", true), row("subtasks", "2", true), row("tasks", "1", true)]);
    }

    #[test]
    fn natural_keys_settings_and_link_table() {
        let c = conn();
        c.execute("INSERT INTO settings (key, value) VALUES ('profile_first_name', 'A')", []).unwrap();
        db::set_setting(&c, "profile_first_name", "B").unwrap();
        assert_eq!(dirty(&c).iter().filter(|d| d.0 == "settings").cloned().collect::<Vec<_>>(), vec![row("settings", "profile_first_name", false)]);
        assert_eq!(uid_of(&c, "settings", "profile_first_name").unwrap(), None, "die Kennung wird aus dem Schlüssel berechnet (UUID v5), nicht in SQLite");
        clear(&c);

        c.execute("DELETE FROM settings WHERE key = 'profile_first_name'", []).unwrap();
        assert_eq!(dirty(&c), vec![row("settings", "profile_first_name", true)]);
        db::set_setting(&c, "profile_first_name", "C").unwrap();
        assert_eq!(dirty(&c), vec![row("settings", "profile_first_name", false)], "wieder angelegt");
        clear(&c);

        // Schlüssel umbenennen: alter Schlüssel gilt als gelöscht, neuer als neu
        c.execute("UPDATE settings SET key = 'profile_last_name' WHERE key = 'profile_first_name'", []).unwrap();
        assert_eq!(dirty(&c), vec![row("settings", "profile_first_name", true), row("settings", "profile_last_name", false)]);

        // Verknüpfungstabelle mit zusammengesetztem Schlüssel
        c.execute("INSERT INTO assistant_projects (name) VALUES ('P')", []).unwrap();
        c.execute("INSERT INTO attachments (name, size, data) VALUES ('a.txt', 1, x'00')", []).unwrap();
        c.execute("INSERT INTO assistant_project_files (project_id, attachment_id) VALUES (1, 1)", []).unwrap();
        clear(&c);
        c.execute("DELETE FROM assistant_projects WHERE id = 1", []).unwrap();
        assert_eq!(dirty(&c), vec![row("assistant_project_files", "1:1", true), row("assistant_projects", "1", true)]);
    }

    #[test]
    fn applying_suppresses_the_triggers_and_always_switches_back() {
        let c = conn();
        applying(&c, |c| {
            c.execute("INSERT INTO buckets (name) VALUES ('Geholt')", []).map_err(|e| e.to_string())?;
            Ok(())
        })
        .unwrap();
        assert!(dirty(&c).is_empty(), "Geholtes wird nicht zurückgeschickt");
        assert_eq!(uid_of(&c, "buckets", "1").unwrap(), None, "die Zuordnung setzt der Abgleich selbst");

        let failed: Result<(), String> = applying(&c, |_| Err("kaputt".into()));
        assert_eq!(failed, Err("kaputt".into()));
        c.execute("INSERT INTO buckets (name) VALUES ('Eigene')", []).unwrap();
        assert_eq!(dirty(&c), vec![row("buckets", "2", false)], "danach hält die Warteschlange wieder fest");
    }

    #[test]
    fn existing_rows_are_picked_up_when_the_tracking_is_added() {
        let c = Connection::open_in_memory().unwrap();
        c.pragma_update(None, "foreign_keys", true).unwrap();
        for sql in &db::MIGRATIONS[..26] {
            c.execute_batch(sql).unwrap();
        }
        c.pragma_update(None, "user_version", 26i64).unwrap();
        c.execute("INSERT INTO buckets (name) VALUES ('Alt')", []).unwrap();
        c.execute("INSERT INTO tasks (bucket_id, title) VALUES (1, 'Alt')", []).unwrap();
        c.execute("INSERT INTO settings (key, value) VALUES ('profile_first_name', 'A')", []).unwrap();

        db::migrate(&c).unwrap();

        assert_eq!(dirty(&c), vec![row("buckets", "1", false), row("settings", "profile_first_name", false), row("tasks", "1", false)]);
        assert!(uid_of(&c, "tasks", "1").unwrap().is_some());
        let n: i64 = c.query_row("SELECT COUNT(DISTINCT uid) FROM sync_map WHERE uid IS NOT NULL", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 2, "jede Zeile hat ihre eigene Kennung");
    }

    #[test]
    fn rows_that_stay_on_this_computer_are_tracked_too_and_filtered_when_sending() {
        // Die Trigger erfassen alles; ob eine Seite „nur auf diesem Rechner“ bleibt, hängt von Ordnern ab (Vererbung) und
        // wird beim Senden entschieden (Schritt 2b). Hier nur: das Umstellen allein ist eine Änderung der Zeile.
        let c = conn();
        c.execute("INSERT INTO doc_pages (title) VALUES ('P')", []).unwrap();
        clear(&c);
        c.execute("UPDATE doc_pages SET local_only = 1 WHERE id = 1", []).unwrap();
        assert_eq!(dirty(&c), vec![row("doc_pages", "1", false)]);
    }
}
