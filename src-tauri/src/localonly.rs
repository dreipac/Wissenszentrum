//! Einträge, die nicht synchronisiert werden („nur auf diesem Rechner“).
//!
//! Seiten, Ordner und Diagramme tragen das Merkmal `local_only`. Bei einem Ordner gilt es für alles darin. Solche Einträge
//! dürfen nie in den Stand im Abgleich-Ordner gelangen, zählen nicht zum Fingerabdruck und müssen das Laden eines fremden
//! Standes überleben. Dieses Modul rechnet aus, was dazugehört (`scope`), nimmt es aus einer Kopie des Standes heraus
//! (`strip`) und rettet es über das Laden hinweg (`save` und `restore`).

use rusqlite::{params, Connection, OptionalExtension};
use std::collections::{HashMap, HashSet};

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

impl Scope {
    pub fn is_empty(&self) -> bool {
        self.pages.is_empty() && self.diagrams.is_empty()
    }
}

/// `1,2,3` für `IN (...)`. Eine leere Liste ist in SQLite erlaubt.
pub fn list(ids: &[i64]) -> String {
    ids.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(",")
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

/// Nimmt alles Lokale aus dieser Datenbank heraus (gedacht für die Kopie, die in den Abgleich-Ordner geht). Danach wird die
/// Datei neu aufgebaut, damit gelöschter Inhalt nicht in ungenutzten Bereichen der Datei liegen bleibt.
pub fn strip(conn: &Connection) -> Result<(), String> {
    conn.pragma_update(None, "foreign_keys", true).map_err(db_err)?;
    conn.pragma_update(None, "secure_delete", true).map_err(db_err)?;
    let scope = scope(conn)?;
    conn.execute_batch(&format!(
        "DELETE FROM doc_pages WHERE id IN ({});
         DELETE FROM strategies WHERE id IN ({});
         DELETE FROM doc_images WHERE id IN ({});
         DELETE FROM attachments WHERE id IN ({});",
        list(&scope.pages),
        list(&scope.diagrams),
        list(&scope.images),
        list(&scope.files)
    ))
    .map_err(db_err)?;
    // Ohne WAL-Datei und mit neu aufgebauten Seiten: nichts vom Gelöschten bleibt lesbar
    let _ = conn.pragma_update(None, "journal_mode", "DELETE");
    conn.execute_batch("VACUUM").map_err(db_err)
}

// --- Retten über das Laden hinweg ---------------------------------------------------

#[derive(Debug, Clone)]
struct PageRow {
    id: i64,
    parent_id: Option<i64>,
    title: String,
    content: String,
    plain: String,
    position: i64,
    favorite: i64,
    created_at: String,
    updated_at: String,
    kind: String,
    layout: String,
    local_only: i64,
}

#[derive(Debug, Clone)]
struct DiagramRow {
    id: i64,
    title: String,
    updated_at: String,
    doc: String,
    local_only: i64,
}

#[derive(Debug, Clone)]
struct ImageRow {
    id: i64,
    mime: String,
    data: Vec<u8>,
    created_at: String,
}

#[derive(Debug, Clone)]
struct FileRow {
    id: i64,
    name: String,
    mime: String,
    size: i64,
    data: Vec<u8>,
    created_at: String,
}

/// Das Lokale samt den Verknüpfungen, die der geladene Stand nicht mehr kennt.
#[derive(Debug, Clone, Default)]
pub struct Rescue {
    pages: Vec<PageRow>,
    diagrams: Vec<DiagramRow>,
    images: Vec<ImageRow>,
    files: Vec<FileRow>,
    /// Logbuch-Einträge, die auf ein lokales Diagramm verwiesen: (Eintrag, Diagramm)
    journal: Vec<(i64, i64)>,
    /// Projekte des Assistenten, die auf eine lokale Seite oder einen lokalen Ordner verwiesen: (Projekt, Seite)
    projects: Vec<(i64, i64)>,
}

impl Rescue {
    pub fn is_empty(&self) -> bool {
        self.pages.is_empty() && self.diagrams.is_empty()
    }
}

pub fn save(conn: &Connection) -> Result<Rescue, String> {
    let scope = scope(conn)?;
    let mut rescue = Rescue::default();
    if scope.is_empty() {
        return Ok(rescue);
    }
    {
        let mut stmt = conn
            .prepare(&format!(
                "SELECT id, parent_id, title, content, plain, position, favorite, created_at, updated_at, kind, layout, local_only FROM doc_pages WHERE id IN ({}) ORDER BY id",
                list(&scope.pages)
            ))
            .map_err(db_err)?;
        rescue.pages = stmt
            .query_map([], |r| {
                Ok(PageRow {
                    id: r.get(0)?,
                    parent_id: r.get(1)?,
                    title: r.get(2)?,
                    content: r.get(3)?,
                    plain: r.get(4)?,
                    position: r.get(5)?,
                    favorite: r.get(6)?,
                    created_at: r.get(7)?,
                    updated_at: r.get(8)?,
                    kind: r.get(9)?,
                    layout: r.get(10)?,
                    local_only: r.get(11)?,
                })
            })
            .map_err(db_err)?
            .collect::<Result<_, _>>()
            .map_err(db_err)?;
    }
    {
        let mut stmt = conn
            .prepare(&format!("SELECT id, title, updated_at, doc, local_only FROM strategies WHERE id IN ({}) ORDER BY id", list(&scope.diagrams)))
            .map_err(db_err)?;
        rescue.diagrams = stmt
            .query_map([], |r| Ok(DiagramRow { id: r.get(0)?, title: r.get(1)?, updated_at: r.get(2)?, doc: r.get(3)?, local_only: r.get(4)? }))
            .map_err(db_err)?
            .collect::<Result<_, _>>()
            .map_err(db_err)?;
    }
    {
        let mut stmt = conn
            .prepare(&format!("SELECT id, mime, data, created_at FROM doc_images WHERE id IN ({}) ORDER BY id", list(&scope.images)))
            .map_err(db_err)?;
        rescue.images = stmt
            .query_map([], |r| Ok(ImageRow { id: r.get(0)?, mime: r.get(1)?, data: r.get(2)?, created_at: r.get(3)? }))
            .map_err(db_err)?
            .collect::<Result<_, _>>()
            .map_err(db_err)?;
    }
    {
        let mut stmt = conn
            .prepare(&format!("SELECT id, name, mime, size, data, created_at FROM attachments WHERE id IN ({}) ORDER BY id", list(&scope.files)))
            .map_err(db_err)?;
        rescue.files = stmt
            .query_map([], |r| Ok(FileRow { id: r.get(0)?, name: r.get(1)?, mime: r.get(2)?, size: r.get(3)?, data: r.get(4)?, created_at: r.get(5)? }))
            .map_err(db_err)?
            .collect::<Result<_, _>>()
            .map_err(db_err)?;
    }
    let pairs = |sql: String| -> Result<Vec<(i64, i64)>, String> {
        let mut stmt = conn.prepare(&sql).map_err(db_err)?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))).map_err(db_err)?;
        rows.collect::<Result<_, _>>().map_err(db_err)
    };
    rescue.journal = pairs(format!("SELECT id, strategy_id FROM trade_journal WHERE strategy_id IN ({})", list(&scope.diagrams)))?;
    rescue.projects = pairs(format!("SELECT id, doc_id FROM assistant_projects WHERE doc_id IN ({})", list(&scope.pages)))?;
    Ok(rescue)
}

/// Größte ID in der Tabelle, auch früher vergebene (AUTOINCREMENT merkt sich die höchste).
fn highest_id(conn: &Connection, table: &str) -> Result<i64, String> {
    let max: i64 = conn.query_row(&format!("SELECT COALESCE(MAX(id), 0) FROM {table}"), [], |r| r.get(0)).map_err(db_err)?;
    let seq: Option<i64> = conn.query_row("SELECT seq FROM sqlite_sequence WHERE name = ?1", params![table], |r| r.get(0)).optional().map_err(db_err)?;
    Ok(max.max(seq.unwrap_or(0)))
}

/// Gewünschte ID behalten, wenn sie frei ist, sonst eine neue über allem Vorhandenen vergeben.
fn assign(conn: &Connection, table: &str, wanted: &[i64]) -> Result<HashMap<i64, i64>, String> {
    let mut next = highest_id(conn, table)?.max(wanted.iter().copied().max().unwrap_or(0));
    let mut map = HashMap::new();
    for &id in wanted {
        let taken: bool = conn.query_row(&format!("SELECT EXISTS(SELECT 1 FROM {table} WHERE id = ?1)"), params![id], |r| r.get(0)).map_err(db_err)?;
        if taken {
            next += 1;
            map.insert(id, next);
        } else {
            map.insert(id, id);
        }
    }
    Ok(map)
}

/// Ersetzt die Zahlen hinter `mark` (z. B. `data-image-id="`) nach `map`.
fn rewrite_attr(content: &str, mark: &str, map: &HashMap<i64, i64>) -> String {
    let mut out = String::with_capacity(content.len());
    let mut rest = content;
    while let Some(at) = rest.find(mark) {
        out.push_str(&rest[..at + mark.len()]);
        rest = &rest[at + mark.len()..];
        let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
        match digits.parse::<i64>().ok().and_then(|id| map.get(&id)) {
            Some(new) => out.push_str(&new.to_string()),
            None => out.push_str(&digits),
        }
        rest = &rest[digits.len()..];
    }
    out.push_str(rest);
    out
}

/// Verweise in einem Diagramm auf Seiten und Ordner (`link.kind` doc/folder) auf die neuen IDs umstellen.
fn rewrite_diagram_links(doc: &str, pages: &HashMap<i64, i64>) -> String {
    let Ok(mut value) = serde_json::from_str::<serde_json::Value>(doc) else { return doc.to_string() };
    let mut changed = false;
    if let Some(nodes) = value.get_mut("nodes").and_then(|n| n.as_array_mut()) {
        for node in nodes {
            let Some(link) = node.get_mut("link") else { continue };
            let is_page = matches!(link.get("kind").and_then(|k| k.as_str()), Some("doc") | Some("folder"));
            if !is_page {
                continue;
            }
            if let Some(new) = link.get("id").and_then(|i| i.as_i64()).and_then(|id| pages.get(&id)) {
                if link["id"].as_i64() != Some(*new) {
                    link["id"] = serde_json::Value::from(*new);
                    changed = true;
                }
            }
        }
    }
    if changed {
        serde_json::to_string(&value).unwrap_or_else(|_| doc.to_string())
    } else {
        doc.to_string()
    }
}

/// Setzt das Gerettete in die frisch geladene Datenbank. IDs bleiben, solange sie frei sind; sonst bekommen die Einträge neue,
/// und alles, was auf sie zeigt (Oberordner, Bilder, Anhänge, Verweise in Diagrammen), wird mit umgestellt. Ganz oder gar nicht.
pub fn restore(conn: &Connection, rescue: &Rescue) -> Result<(), String> {
    if rescue.is_empty() {
        return Ok(());
    }
    let tx = conn.unchecked_transaction().map_err(db_err)?;
    let page_map = assign(&tx, "doc_pages", &rescue.pages.iter().map(|p| p.id).collect::<Vec<_>>())?;
    let diagram_map = assign(&tx, "strategies", &rescue.diagrams.iter().map(|d| d.id).collect::<Vec<_>>())?;
    let image_map = assign(&tx, "doc_images", &rescue.images.iter().map(|i| i.id).collect::<Vec<_>>())?;
    let file_map = assign(&tx, "attachments", &rescue.files.iter().map(|f| f.id).collect::<Vec<_>>())?;

    for image in &rescue.images {
        tx.execute("INSERT INTO doc_images (id, mime, data, created_at) VALUES (?1, ?2, ?3, ?4)", params![image_map[&image.id], image.mime, image.data, image.created_at]).map_err(db_err)?;
    }
    for file in &rescue.files {
        tx.execute(
            "INSERT INTO attachments (id, name, mime, size, data, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![file_map[&file.id], file.name, file.mime, file.size, file.data, file.created_at],
        )
        .map_err(db_err)?;
    }

    // Seiten: Oberordner zuerst. Ein Oberordner außerhalb des Geretteten bleibt, wenn es ihn im geladenen Stand gibt, sonst Hauptebene.
    let rescued: HashSet<i64> = rescue.pages.iter().map(|p| p.id).collect();
    let mut pending: Vec<&PageRow> = rescue.pages.iter().collect();
    let mut done: HashSet<i64> = HashSet::new();
    while !pending.is_empty() {
        let before = pending.len();
        let mut later = Vec::new();
        for page in pending {
            if page.parent_id.map(|p| rescued.contains(&p) && !done.contains(&p)).unwrap_or(false) {
                later.push(page);
                continue;
            }
            let parent = match page.parent_id {
                Some(p) if rescued.contains(&p) => Some(page_map[&p]),
                Some(p) => tx
                    .query_row("SELECT id FROM doc_pages WHERE id = ?1", params![p], |r| r.get::<_, i64>(0))
                    .optional()
                    .map_err(db_err)?,
                None => None,
            };
            let content = rewrite_attr(&rewrite_attr(&page.content, "data-image-id=\"", &image_map), "data-file-id=\"", &file_map);
            tx.execute(
                "INSERT INTO doc_pages (id, parent_id, title, content, plain, position, favorite, created_at, updated_at, kind, layout, local_only)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
                params![page_map[&page.id], parent, page.title, content, page.plain, page.position, page.favorite, page.created_at, page.updated_at, page.kind, page.layout, page.local_only],
            )
            .map_err(db_err)?;
            done.insert(page.id);
        }
        if later.len() == before {
            return Err("Die lokalen Seiten konnten nicht wiederhergestellt werden (Ordnerstruktur ungültig).".into());
        }
        pending = later;
    }

    for diagram in &rescue.diagrams {
        let doc = rewrite_diagram_links(&diagram.doc, &page_map);
        tx.execute(
            "INSERT INTO strategies (id, title, updated_at, doc, local_only) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![diagram_map[&diagram.id], diagram.title, diagram.updated_at, doc, diagram.local_only],
        )
        .map_err(db_err)?;
    }
    for (entry, diagram) in &rescue.journal {
        tx.execute("UPDATE trade_journal SET strategy_id = ?1 WHERE id = ?2 AND strategy_id IS NULL", params![diagram_map[diagram], entry]).map_err(db_err)?;
    }
    for (project, page) in &rescue.projects {
        tx.execute("UPDATE assistant_projects SET doc_id = ?1 WHERE id = ?2 AND doc_id IS NULL", params![page_map[page], project]).map_err(db_err)?;
    }
    tx.commit().map_err(db_err)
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

    #[test]
    fn rewrite_changes_only_mapped_ids() {
        let map: HashMap<i64, i64> = [(3, 30), (4, 4)].into_iter().collect();
        let out = rewrite_attr("<img data-image-id=\"3\"><img data-image-id=\"4\"><img data-image-id=\"9\"> x", "data-image-id=\"", &map);
        assert_eq!(out, "<img data-image-id=\"30\"><img data-image-id=\"4\"><img data-image-id=\"9\"> x");
        let pages: HashMap<i64, i64> = [(7, 70)].into_iter().collect();
        let doc = r#"{"nodes":[{"id":"a","link":{"kind":"doc","id":7}},{"id":"b","link":{"kind":"note","id":7}}],"edges":[]}"#;
        let out: serde_json::Value = serde_json::from_str(&rewrite_diagram_links(doc, &pages)).unwrap();
        assert_eq!(out["nodes"][0]["link"]["id"], 70);
        assert_eq!(out["nodes"][1]["link"]["id"], 7, "Notizen gehören zum Abgleich");
    }

    #[test]
    fn save_and_restore_survive_a_replaced_database_with_taken_ids() {
        let a = conn();
        let secret = page(&a, None, "Geheim", "folder", true);
        let inner = page(&a, Some(secret), "Innen", "page", false);
        a.execute("INSERT INTO doc_images (id, mime, data) VALUES (1, 'image/png', x'01')", []).unwrap();
        a.execute("UPDATE doc_pages SET content = '<img data-image-id=\"1\">' WHERE id = ?1", [inner]).unwrap();
        let d = crate::diagrams::create_diagram_with(&a, "Plan", true).unwrap();
        a.execute("UPDATE strategies SET doc = ?1 WHERE id = ?2", params![format!(r#"{{"nodes":[{{"id":"n","shape":"card","icon":"","color":"","title":"T","text":"","symbol":"","link":{{"kind":"doc","id":{inner},"url":""}},"x":0,"y":0,"w":210,"h":78}}],"edges":[]}}"#), d]).unwrap();
        let rescue = save(&a).unwrap();
        assert!(!rescue.is_empty());

        // „Geladener Stand“: andere Datenbank, in der dieselben IDs schon vergeben sind
        let b = conn();
        let other_folder = page(&b, None, "Fremd", "folder", false);
        let other_page = page(&b, Some(other_folder), "Fremd 2", "page", false);
        b.execute("INSERT INTO doc_images (id, mime, data) VALUES (1, 'image/png', x'ff')", []).unwrap();
        crate::diagrams::create_diagram(&b, "Fremd").unwrap();
        assert_eq!((other_folder, other_page), (secret, inner), "die IDs kollidieren absichtlich");

        restore(&b, &rescue).unwrap();
        let pages = crate::docs::list_pages(&b).unwrap();
        assert_eq!(pages.len(), 4);
        let secret_new = pages.iter().find(|p| p.title == "Geheim").unwrap();
        let inner_new = pages.iter().find(|p| p.title == "Innen").unwrap();
        assert!(secret_new.id != other_folder && inner_new.id != other_page, "neue IDs statt Überschreiben");
        assert_eq!(inner_new.parent_id, Some(secret_new.id));
        assert!(inner_new.local_effective && inner_new.local_from == Some(secret_new.id));
        let fremd = pages.iter().find(|p| p.title == "Fremd 2").unwrap();
        assert!(!fremd.local_effective, "Fremdes bleibt synchronisiert");

        let image_id: i64 = b.query_row("SELECT id FROM doc_images WHERE data = x'01'", [], |r| r.get(0)).unwrap();
        assert_ne!(image_id, 1, "Bild bekam eine neue ID");
        assert!(inner_new.content.contains(&format!("data-image-id=\"{image_id}\"")), "{}", inner_new.content);
        let kept: Vec<u8> = b.query_row("SELECT data FROM doc_images WHERE id = 1", [], |r| r.get(0)).unwrap();
        assert_eq!(kept, [0xff], "das fremde Bild bleibt unberührt");

        let diagram = crate::diagrams::list_diagrams(&b).unwrap().into_iter().find(|x| x.title == "Plan").unwrap();
        assert!(diagram.local_only);
        assert_eq!(diagram.nodes[0].link.as_ref().unwrap().id, Some(inner_new.id), "Verweis im Diagramm folgt der Seite");
    }

    #[test]
    fn restore_without_collisions_keeps_ids_and_reattaches_links() {
        let a = conn();
        let folder = page(&a, None, "Projekte", "folder", false);
        let secret = page(&a, Some(folder), "Geheim", "page", true);
        let d = crate::diagrams::create_diagram_with(&a, "Plan", true).unwrap();
        a.execute("INSERT INTO assistant_projects (name, doc_id) VALUES ('P', ?1)", [secret]).unwrap();
        let rescue = save(&a).unwrap();

        // Stand, wie ihn ein Push erzeugt: ohne das Lokale, Verknüpfungen leer
        strip(&a).unwrap();
        assert!(crate::docs::list_pages(&a).unwrap().iter().all(|p| p.id != secret));
        let project_doc: Option<i64> = a.query_row("SELECT doc_id FROM assistant_projects", [], |r| r.get(0)).unwrap();
        assert_eq!(project_doc, None);

        restore(&a, &rescue).unwrap();
        let pages = crate::docs::list_pages(&a).unwrap();
        let restored = pages.iter().find(|p| p.id == secret).unwrap();
        assert_eq!((restored.parent_id, restored.title.as_str()), (Some(folder), "Geheim"));
        assert!(crate::diagrams::list_diagrams(&a).unwrap().iter().any(|x| x.id == d && x.local_only));
        let project_doc: Option<i64> = a.query_row("SELECT doc_id FROM assistant_projects", [], |r| r.get(0)).unwrap();
        assert_eq!(project_doc, Some(secret), "Projekt zeigt wieder auf die lokale Seite");
    }
}
