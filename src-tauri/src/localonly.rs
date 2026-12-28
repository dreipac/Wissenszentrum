//! Einträge, die nicht synchronisiert werden („nur auf diesem Rechner“).
//!
//! Seiten, Ordner und Diagramme tragen das Merkmal `local_only`. Bei einem Ordner gilt es für alles darin. Solche Einträge
//! verlassen den Rechner nie: Dieses Modul rechnet aus, was dazugehört (`scope`), und der Abgleich (`wire::Scope`) schließt
//! es vom Senden aus.

use rusqlite::Connection;
use std::collections::HashSet;

fn db_err(e: rusqlite::Error) -> String {
    e.to_string()
}

/// Alles, was auf diesem Rechner bleibt.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Scope {
    /// Seiten und Ordner: selbst markiert oder unter einem markierten Ordner
    pub pages: Vec<i64>,
    pub diagrams: Vec<i64>,
    /// Bilder, die nur lokale Seiten verwenden
    pub images: Vec<i64>,
    /// Anhänge, die nur lokale Seiten verwenden (nicht synchronisierte Seiten, aber keine Notiz und kein Projekt)
    pub files: Vec<i64>,
}

fn ids(conn: &Connection, sql: &str) -> Result<Vec<i64>, String> {
    let mut stmt = conn.prepare(sql).map_err(db_err)?;
    let rows = stmt.query_map([], |r| r.get::<_, i64>(0)).map_err(db_err)?;
    rows.collect::<Result<_, _>>().map_err(db_err)
}

fn contents(conn: &Connection, sql: &str) -> Result<Vec<String>, String> {
    let mut stmt = conn.prepare(sql).map_err(db_err)?;
    let rows = stmt.query_map([], |r| r.get::<_, String>(0)).map_err(db_err)?;
    rows.collect::<Result<_, _>>().map_err(db_err)
}

pub fn scope(conn: &Connection) -> Result<Scope, String> {
    // Seiten: der Baum wird über die Eltern-IDs abgelaufen
    let mut stmt = conn.prepare("SELECT id, parent_id, local_only FROM doc_pages").map_err(db_err)?;
    let rows: Vec<(i64, Option<i64>, bool)> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, i64>(2)? != 0)))
        .map_err(db_err)?
        .collect::<Result<_, _>>()
        .map_err(db_err)?;
    let mut local: HashSet<i64> = rows.iter().filter(|r| r.2).map(|r| r.0).collect();
    loop {
        let before = local.len();
        for (id, parent, _) in &rows {
            if parent.map(|p| local.contains(&p)).unwrap_or(false) {
                local.insert(*id);
            }
        }
        if local.len() == before {
            break;
        }
    }
    let mut pages: Vec<i64> = local.iter().copied().collect();
    pages.sort_unstable();

    let diagrams = ids(conn, "SELECT id FROM strategies WHERE local_only <> 0 ORDER BY id")?;

    // Bilder und Anhänge: nur das, was ausschließlich lokale Seiten brauchen
    let mut local_images: HashSet<i64> = HashSet::new();
    let mut local_files: HashSet<i64> = HashSet::new();
    let mut shared_images: HashSet<i64> = HashSet::new();
    let mut shared_files: HashSet<i64> = HashSet::new();
    let mut stmt = conn.prepare("SELECT id, content FROM doc_pages WHERE content LIKE '%data-image-id%' OR content LIKE '%data-file-id%'").map_err(db_err)?;
    let page_rows: Vec<(i64, String)> = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).map_err(db_err)?.collect::<Result<_, _>>().map_err(db_err)?;
    for (id, content) in page_rows {
        let images = crate::docs::referenced_image_ids(&content);
        let files = crate::files::referenced_ids(&content);
        if local.contains(&id) {
            local_images.extend(images);
            local_files.extend(files);
        } else {
            shared_images.extend(images);
            shared_files.extend(files);
        }
    }
    for content in contents(conn, "SELECT content FROM notes WHERE content LIKE '%data-file-id%'")? {
        shared_files.extend(crate::files::referenced_ids(&content));
    }
    shared_files.extend(ids(conn, "SELECT attachment_id FROM assistant_project_files")?);
    let existing_images: HashSet<i64> = ids(conn, "SELECT id FROM doc_images")?.into_iter().collect();
    let existing_files: HashSet<i64> = ids(conn, "SELECT id FROM attachments")?.into_iter().collect();
    let mut images: Vec<i64> = local_images.difference(&shared_images).copied().filter(|i| existing_images.contains(i)).collect();
    let mut files: Vec<i64> = local_files.difference(&shared_files).copied().filter(|i| existing_files.contains(i)).collect();
    images.sort_unstable();
    files.sort_unstable();
    Ok(Scope { pages, diagrams, images, files })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conn() -> Connection {
        let c = Connection::open_in_memory().unwrap();
        crate::db::init(&c).unwrap();
        c
    }

    fn page(c: &Connection, parent: Option<i64>, title: &str, kind: &str, local: bool) -> i64 {
        crate::docs::create_page_with(c, parent, title, kind, local).unwrap().id
    }

    #[test]
    fn scope_follows_folders_down_and_media_only_when_exclusive() {
        let c = conn();
        let secret = page(&c, None, "Geheim", "folder", true);
        let inner = page(&c, Some(secret), "Innen", "page", false);
        let open = page(&c, None, "Offen", "page", false);
        c.execute("INSERT INTO doc_images (id, mime, data) VALUES (1, 'image/png', x'01'), (2, 'image/png', x'02')", []).unwrap();
        c.execute("INSERT INTO attachments (id, name, size, data) VALUES (5, 'a.pdf', 1, x'01'), (6, 'b.pdf', 1, x'02'), (7, 'c.pdf', 1, x'03')", []).unwrap();
        c.execute(
            "UPDATE doc_pages SET content = '<img data-image-id=\"1\"><img data-image-id=\"2\"><div data-file-id=\"5\"></div><div data-file-id=\"6\"></div>' WHERE id = ?1",
            [inner],
        )
        .unwrap();
        // Bild 2 und Anhang 6 braucht auch eine offene Seite, Anhang 7 eine Notiz
        c.execute("UPDATE doc_pages SET content = '<img data-image-id=\"2\"><div data-file-id=\"6\"></div>' WHERE id = ?1", [open]).unwrap();
        c.execute("INSERT INTO notes (title, content) VALUES ('N', '<div data-file-id=\"7\"></div>')", []).unwrap();
        c.execute("UPDATE doc_pages SET content = content || '<div data-file-id=\"7\"></div>' WHERE id = ?1", [inner]).unwrap();
        let d = crate::diagrams::create_diagram_with(&c, "Lokal", true).unwrap();
        crate::diagrams::create_diagram(&c, "Offen").unwrap();

        let s = scope(&c).unwrap();
        assert_eq!(s.pages, [secret, inner]);
        assert_eq!(s.diagrams, [d]);
        assert_eq!(s.images, [1], "Bild 2 nutzt auch eine offene Seite");
        assert_eq!(s.files, [5], "Anhang 6 nutzt auch eine offene Seite, Anhang 7 eine Notiz");
    }
}
