//! Diagramme: freie Knoten und Verbindungen auf einer Zeichenfläche (Organigramme, Systemübersichten, Wirkungsketten).
//!
//! Ein Diagramm ist ein Dokument: Der Editor hält den ganzen Stand im Speicher (so geht Rückgängig) und schickt ihn
//! beim Speichern in einem Zug. Das Dokument liegt als JSON in `strategies.doc`. Die Tabelle heißt aus historischen
//! Gründen noch so: Diagramme gingen aus den „Strategien“ hervor, und das Trading-Logbuch verweist weiter auf diese
//! Zeilen (`trade_journal.strategy_id`). Bestehende Strategien hat die Migration 24 als Diagramme übernommen; die
//! alten Tabellen `strategy_nodes` und `strategy_edges` bleiben unberührt als Sicherung liegen.
//!
//! `updated_at` ist UTC im Format `YYYY-MM-DD HH:MM:SS` und ändert sich bei jedem Speichern.

use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

const MAX_TITLE: usize = 120;
const MAX_NODE_TITLE: usize = 300;
const MAX_TEXT: usize = 5_000;
const MAX_SYMBOL: usize = 30;
const MAX_LABEL: usize = 80;
const MAX_ID: usize = 40;
const MAX_ICON: usize = 30;
const MAX_NODES: usize = 1_500;
const MAX_EDGES: usize = 3_000;
const MAX_COORD: f64 = 100_000.0;
const MIN_SIZE: f64 = 20.0;
const MAX_SIZE: f64 = 4_000.0;

const SHAPES: [&str; 8] = ["card", "rect", "pill", "ellipse", "diamond", "note", "text", "frame"];
const COLORS: [&str; 9] = ["", "blue", "green", "amber", "red", "purple", "pink", "teal", "gray"];
const POLARITIES: [&str; 3] = ["", "positive", "negative"];
const LINES: [&str; 3] = ["curve", "straight", "elbow"];
const ARROWS: [&str; 4] = ["none", "end", "start", "both"];
const SIDES: [&str; 5] = ["", "top", "right", "bottom", "left"];
const LINK_KINDS: [&str; 4] = ["note", "doc", "folder", "url"];
const MAX_URL: usize = 2_000;

fn default_line() -> String {
    "curve".into()
}

fn default_arrow() -> String {
    "end".into()
}

/// Ein Verweis von einem Element auf etwas anderes: eine Notiz, eine Seite oder einen Ordner der Dokumentation (über ihre
/// Nummer) oder eine Adresse im Netz. Ob das Ziel noch existiert, prüft erst die Oberfläche beim Anzeigen: wird es
/// gelöscht, bleibt der Verweis stehen und zeigt das an.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Link {
    /// `note`, `doc` (Seite der Dokumentation), `folder` (Ordner der Dokumentation) oder `url`
    pub kind: String,
    /// Nummer des Ziels, bei `url` leer
    #[serde(default)]
    pub id: Option<i64>,
    /// Adresse, nur bei `url`
    #[serde(default)]
    pub url: String,
}

/// Ein Element der Zeichenfläche. Die Form bestimmt, wie es aussieht (Karte mit Symbol, Rechteck, Ellipse, Raute,
/// Notizzettel, freier Text oder ein Rahmen, der andere Elemente einfasst).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Node {
    pub id: String,
    pub shape: String,
    /// Name eines Symbols aus der Auswahl der Oberfläche (z. B. `server`), leer = keines
    #[serde(default)]
    pub icon: String,
    /// Farbe aus der Palette, leer = neutral
    #[serde(default)]
    pub color: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub text: String,
    /// Verknüpftes Handelssymbol, leer = keines
    #[serde(default)]
    pub symbol: String,
    /// Verweis auf eine Notiz, Seite, einen Ordner oder eine Adresse
    #[serde(default)]
    pub link: Option<Link>,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// Eine gerichtete Verbindung. Die Seite (`from_side`, `to_side`) ist leer, wenn sie sich nach der Lage der Knoten richtet.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Edge {
    pub id: String,
    pub from: String,
    pub to: String,
    #[serde(default)]
    pub label: String,
    /// `positive` verstärkt, `negative` schwächt oder bremst, leer = neutral
    #[serde(default)]
    pub polarity: String,
    #[serde(default = "default_line")]
    pub line: String,
    #[serde(default)]
    pub dash: bool,
    #[serde(default = "default_arrow")]
    pub arrow: String,
    #[serde(default)]
    pub color: String,
    #[serde(default)]
    pub from_side: String,
    #[serde(default)]
    pub to_side: String,
}

/// Der gespeicherte Inhalt eines Diagramms.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Doc {
    #[serde(default)]
    pub nodes: Vec<Node>,
    #[serde(default)]
    pub edges: Vec<Edge>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Diagram {
    pub id: i64,
    pub title: String,
    pub updated_at: String,
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    /// Nicht synchronisieren: bleibt auf diesem Rechner
    pub local_only: bool,
}

fn db_err(e: rusqlite::Error) -> String {
    e.to_string()
}

fn clean_title(title: &str) -> Result<String, String> {
    let title = title.trim();
    if title.is_empty() {
        return Err("Bitte gib einen Namen ein.".into());
    }
    if title.chars().count() > MAX_TITLE {
        return Err(format!("Der Name darf höchstens {MAX_TITLE} Zeichen lang sein."));
    }
    Ok(title.to_string())
}

fn clamp(v: f64, min: f64, max: f64, what: &str) -> Result<f64, String> {
    if !v.is_finite() {
        return Err(format!("Ungültige {what}."));
    }
    Ok(v.clamp(min, max).round())
}

fn one_of(value: &str, allowed: &[&str], what: &str) -> Result<(), String> {
    if allowed.contains(&value) {
        Ok(())
    } else {
        Err(format!("Unbekannte {what}."))
    }
}

/// Prüft eine Adresse, die geöffnet werden soll. Erlaubt sind nur Web-Adressen und E-Mail-Adressen, damit ein Verweis nie
/// etwas anderes (eine Datei, ein Programm) starten kann. Liefert die bereinigte Adresse.
pub fn check_url(url: &str) -> Result<String, String> {
    let url = url.trim();
    if url.chars().count() > MAX_URL {
        return Err(format!("Eine Adresse darf höchstens {MAX_URL} Zeichen lang sein."));
    }
    if url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("Eine Adresse darf keine Leerzeichen enthalten.".into());
    }
    let lower = url.to_lowercase();
    let rest = ["http://", "https://", "mailto:"].iter().find_map(|p| lower.strip_prefix(p));
    match rest {
        Some(rest) if !rest.is_empty() => Ok(url.to_string()),
        Some(_) => Err("Die Adresse ist unvollständig.".into()),
        None => Err("Eine Adresse muss mit http://, https:// oder mailto: beginnen.".into()),
    }
}

fn validate_link(mut link: Link) -> Result<Link, String> {
    one_of(&link.kind, &LINK_KINDS, "Art des Verweises")?;
    if link.kind == "url" {
        link.id = None;
        link.url = check_url(&link.url)?;
    } else {
        match link.id {
            Some(id) if id > 0 => {}
            _ => return Err("Der Verweis zeigt auf nichts.".into()),
        }
        link.url = String::new();
    }
    Ok(link)
}

fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.chars().count() <= MAX_ID && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Prüft und bereinigt ein Dokument. Fehlerhafte Eingaben lehnt es ab, statt sie stillschweigend zu verändern; nur
/// Zahlen werden in den erlaubten Bereich gebracht und gerundet.
pub fn validate(doc: Doc) -> Result<Doc, String> {
    if doc.nodes.len() > MAX_NODES {
        return Err(format!("Ein Diagramm darf höchstens {MAX_NODES} Elemente haben."));
    }
    if doc.edges.len() > MAX_EDGES {
        return Err(format!("Ein Diagramm darf höchstens {MAX_EDGES} Verbindungen haben."));
    }

    let mut ids = HashSet::new();
    let mut nodes = Vec::with_capacity(doc.nodes.len());
    for mut n in doc.nodes {
        if !valid_id(&n.id) {
            return Err("Ungültige Kennung eines Elements.".into());
        }
        if !ids.insert(n.id.clone()) {
            return Err("Zwei Elemente haben dieselbe Kennung.".into());
        }
        one_of(&n.shape, &SHAPES, "Form")?;
        one_of(&n.color, &COLORS, "Farbe")?;
        if n.icon.chars().count() > MAX_ICON || !n.icon.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') {
            return Err("Ungültiges Symbol.".into());
        }
        if n.title.chars().count() > MAX_NODE_TITLE {
            return Err(format!("Ein Titel darf höchstens {MAX_NODE_TITLE} Zeichen lang sein."));
        }
        if n.text.chars().count() > MAX_TEXT {
            return Err(format!("Ein Text darf höchstens {MAX_TEXT} Zeichen lang sein."));
        }
        n.symbol = n.symbol.trim().to_uppercase();
        if n.symbol.chars().count() > MAX_SYMBOL {
            return Err(format!("Ein Handelssymbol darf höchstens {MAX_SYMBOL} Zeichen lang sein."));
        }
        n.link = n.link.take().map(validate_link).transpose()?;
        n.x = clamp(n.x, -MAX_COORD, MAX_COORD, "Position")?;
        n.y = clamp(n.y, -MAX_COORD, MAX_COORD, "Position")?;
        n.w = clamp(n.w, MIN_SIZE, MAX_SIZE, "Größe")?;
        n.h = clamp(n.h, MIN_SIZE, MAX_SIZE, "Größe")?;
        nodes.push(n);
    }

    let mut edge_ids = HashSet::new();
    let mut pairs = HashSet::new();
    let mut edges = Vec::with_capacity(doc.edges.len());
    for mut e in doc.edges {
        if !valid_id(&e.id) || !edge_ids.insert(e.id.clone()) {
            return Err("Ungültige oder doppelte Kennung einer Verbindung.".into());
        }
        if !ids.contains(&e.from) || !ids.contains(&e.to) {
            return Err("Eine Verbindung führt zu einem Element, das es nicht gibt.".into());
        }
        if e.from == e.to {
            return Err("Ein Element kann nicht mit sich selbst verbunden werden.".into());
        }
        if !pairs.insert((e.from.clone(), e.to.clone())) {
            return Err("Diese Verbindung gibt es bereits.".into());
        }
        one_of(&e.polarity, &POLARITIES, "Wirkung der Verbindung")?;
        one_of(&e.line, &LINES, "Linienart")?;
        one_of(&e.arrow, &ARROWS, "Pfeilart")?;
        one_of(&e.color, &COLORS, "Farbe")?;
        one_of(&e.from_side, &SIDES, "Seite")?;
        one_of(&e.to_side, &SIDES, "Seite")?;
        e.label = e.label.trim().to_string();
        if e.label.chars().count() > MAX_LABEL {
            return Err(format!("Die Beschriftung darf höchstens {MAX_LABEL} Zeichen lang sein."));
        }
        edges.push(e);
    }
    Ok(Doc { nodes, edges })
}

/// Liest das gespeicherte Dokument; ein leeres oder beschädigtes ergibt ein leeres Diagramm.
fn parse_doc(raw: &str) -> Doc {
    serde_json::from_str(raw).unwrap_or_default()
}

/// Alle Diagramme samt Inhalt, zuletzt bearbeitete zuerst.
pub fn list_diagrams(conn: &Connection) -> Result<Vec<Diagram>, String> {
    let mut stmt = conn.prepare("SELECT id, title, updated_at, doc, local_only FROM strategies ORDER BY updated_at DESC, id DESC").map_err(db_err)?;
    let rows = stmt
        .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, i64>(4)? != 0)))
        .map_err(db_err)?;
    let mut out = Vec::new();
    for row in rows {
        let (id, title, updated_at, raw, local_only) = row.map_err(db_err)?;
        let doc = parse_doc(&raw);
        out.push(Diagram { id, title, updated_at, nodes: doc.nodes, edges: doc.edges, local_only });
    }
    Ok(out)
}

pub fn create_diagram(conn: &Connection, title: &str) -> Result<i64, String> {
    create_diagram_with(conn, title, false)
}

/// Wie `create_diagram`; `local_only` legt das Diagramm so an, dass es nicht synchronisiert wird.
pub fn create_diagram_with(conn: &Connection, title: &str, local_only: bool) -> Result<i64, String> {
    let title = clean_title(title)?;
    conn.execute(
        "INSERT INTO strategies (title, doc, local_only) VALUES (?1, '{\"nodes\":[],\"edges\":[]}', ?2)",
        params![title, local_only as i64],
    )
    .map_err(db_err)?;
    Ok(conn.last_insert_rowid())
}

/// Stellt ein, ob das Diagramm auf diesem Rechner bleibt. Ändert nicht den Zeitpunkt der letzten Bearbeitung.
pub fn set_local_only(conn: &Connection, id: i64, local_only: bool) -> Result<(), String> {
    let changed = conn.execute("UPDATE strategies SET local_only = ?1 WHERE id = ?2", params![local_only as i64, id]).map_err(db_err)?;
    if changed == 0 {
        return Err("Diagramm nicht gefunden.".into());
    }
    Ok(())
}

pub fn rename_diagram(conn: &Connection, id: i64, title: &str) -> Result<(), String> {
    let title = clean_title(title)?;
    let changed = conn
        .execute("UPDATE strategies SET title = ?1, updated_at = datetime('now') WHERE id = ?2", params![title, id])
        .map_err(db_err)?;
    if changed == 0 {
        return Err("Diagramm nicht gefunden.".into());
    }
    Ok(())
}

/// Löscht das Diagramm. Einträge im Logbuch, die darauf verwiesen, bleiben ohne Zuordnung bestehen.
pub fn delete_diagram(conn: &Connection, id: i64) -> Result<(), String> {
    let changed = conn.execute("DELETE FROM strategies WHERE id = ?1", params![id]).map_err(db_err)?;
    if changed == 0 {
        return Err("Diagramm nicht gefunden.".into());
    }
    Ok(())
}

/// Legt eine Kopie mit dem Zusatz „(Kopie)“ an; Verknüpfungen im Logbuch gehören dem Original und bleiben dort.
pub fn duplicate_diagram(conn: &Connection, id: i64) -> Result<i64, String> {
    let (title, doc, local_only): (String, String, i64) = conn
        .query_row("SELECT title, doc, local_only FROM strategies WHERE id = ?1", params![id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .map_err(|_| "Diagramm nicht gefunden.".to_string())?;
    let mut copy: String = title.chars().take(MAX_TITLE - 9).collect();
    copy.push_str(" (Kopie)");
    conn.execute("INSERT INTO strategies (title, doc, local_only) VALUES (?1, ?2, ?3)", params![copy, doc, local_only]).map_err(db_err)?;
    Ok(conn.last_insert_rowid())
}

/// Speichert den ganzen Inhalt und liefert den neuen Änderungszeitpunkt.
pub fn save_diagram(conn: &Connection, id: i64, doc: Doc) -> Result<String, String> {
    let doc = validate(doc)?;
    let json = serde_json::to_string(&doc).map_err(|e| e.to_string())?;
    let changed = conn.execute("UPDATE strategies SET doc = ?1, updated_at = datetime('now') WHERE id = ?2", params![json, id]).map_err(db_err)?;
    if changed == 0 {
        return Err("Diagramm nicht gefunden.".into());
    }
    conn.query_row("SELECT updated_at FROM strategies WHERE id = ?1", params![id], |r| r.get(0)).map_err(db_err)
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

    fn node(id: &str, title: &str) -> Node {
        Node { id: id.into(), shape: "card".into(), icon: String::new(), color: String::new(), title: title.into(), text: String::new(), symbol: String::new(), link: None, x: 10.0, y: 20.0, w: 210.0, h: 78.0 }
    }

    fn edge(id: &str, from: &str, to: &str) -> Edge {
        Edge {
            id: id.into(),
            from: from.into(),
            to: to.into(),
            label: "führt zu".into(),
            polarity: String::new(),
            line: "curve".into(),
            dash: false,
            arrow: "end".into(),
            color: String::new(),
            from_side: String::new(),
            to_side: String::new(),
        }
    }

    #[test]
    fn saves_and_lists_a_diagram() {
        let c = conn();
        let id = create_diagram(&c, "  Netzwerk  ").unwrap();
        let a = Node { symbol: " blk ".into(), ..node("n1", "Router") };
        save_diagram(&c, id, Doc { nodes: vec![a, node("n2", "Switch")], edges: vec![edge("e1", "n1", "n2")] }).unwrap();

        let list = list_diagrams(&c).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].title, "Netzwerk");
        assert_eq!(list[0].nodes.len(), 2);
        assert_eq!(list[0].nodes[0].symbol, "BLK", "Symbole werden groß gespeichert");
        assert_eq!((list[0].edges[0].from.as_str(), list[0].edges[0].to.as_str()), ("n1", "n2"));
    }

    #[test]
    fn a_new_diagram_is_empty() {
        let c = conn();
        create_diagram(&c, "Leer").unwrap();
        let d = &list_diagrams(&c).unwrap()[0];
        assert!(d.nodes.is_empty() && d.edges.is_empty());
        assert!(create_diagram(&c, "   ").is_err());
        assert!(create_diagram(&c, &"x".repeat(MAX_TITLE + 1)).is_err());
    }

    #[test]
    fn rejects_invalid_documents() {
        let c = conn();
        let id = create_diagram(&c, "S").unwrap();
        let save = |nodes: Vec<Node>, edges: Vec<Edge>| save_diagram(&c, id, Doc { nodes, edges });

        assert!(save(vec![node("", "x")], vec![]).is_err(), "leere Kennung");
        assert!(save(vec![node("a b", "x")], vec![]).is_err(), "Kennung mit Leerzeichen");
        assert!(save(vec![node("n1", "a"), node("n1", "b")], vec![]).is_err(), "doppelte Kennung");
        assert!(save(vec![Node { shape: "dreieck".into(), ..node("n1", "x") }], vec![]).is_err(), "unbekannte Form");
        assert!(save(vec![Node { color: "neon".into(), ..node("n1", "x") }], vec![]).is_err(), "unbekannte Farbe");
        assert!(save(vec![Node { icon: "Server!".into(), ..node("n1", "x") }], vec![]).is_err(), "ungültiges Symbol");
        assert!(save(vec![Node { x: f64::NAN, ..node("n1", "x") }], vec![]).is_err(), "keine Zahl");
        assert!(save(vec![Node { text: "x".repeat(MAX_TEXT + 1), ..node("n1", "x") }], vec![]).is_err(), "zu langer Text");
        assert!(save(vec![node("n1", "a")], vec![edge("e1", "n1", "n9")]).is_err(), "Ziel gibt es nicht");
        assert!(save(vec![node("n1", "a")], vec![edge("e1", "n1", "n1")]).is_err(), "Schleife auf sich selbst");
        assert!(save(vec![node("n1", "a"), node("n2", "b")], vec![Edge { line: "wellig".into(), ..edge("e1", "n1", "n2") }]).is_err());
        assert!(save(vec![node("n1", "a"), node("n2", "b")], vec![Edge { arrow: "x".into(), ..edge("e1", "n1", "n2") }]).is_err());
        assert!(save(vec![node("n1", "a"), node("n2", "b")], vec![edge("e1", "n1", "n2"), edge("e2", "n1", "n2")]).is_err(), "keine doppelte Verbindung");
        assert!(save(vec![node("n1", "a"), node("n2", "b")], vec![edge("e1", "n1", "n2"), edge("e2", "n2", "n1")]).is_ok(), "Gegenrichtung ist erlaubt");
        assert!(save_diagram(&c, 999, Doc::default()).is_err(), "unbekanntes Diagramm");
    }

    #[test]
    fn numbers_are_clamped_and_rounded() {
        let c = conn();
        let id = create_diagram(&c, "S").unwrap();
        let n = Node { x: -250_000.0, y: 12.6, w: 5.0, h: 9_999.0, ..node("n1", "x") };
        save_diagram(&c, id, Doc { nodes: vec![n], edges: vec![] }).unwrap();
        let got = &list_diagrams(&c).unwrap()[0].nodes[0];
        assert_eq!((got.x, got.y, got.w, got.h), (-MAX_COORD, 13.0, MIN_SIZE, MAX_SIZE));
    }

    #[test]
    fn a_save_replaces_everything_and_keeps_order() {
        let c = conn();
        let id = create_diagram(&c, "S").unwrap();
        save_diagram(&c, id, Doc { nodes: vec![node("a", "A"), node("b", "B"), node("c", "C")], edges: vec![edge("e1", "a", "b")] }).unwrap();
        save_diagram(&c, id, Doc { nodes: vec![node("c", "C"), node("a", "A")], edges: vec![] }).unwrap();
        let d = &list_diagrams(&c).unwrap()[0];
        assert_eq!(d.nodes.iter().map(|n| n.id.as_str()).collect::<Vec<_>>(), ["c", "a"], "die Reihenfolge (oben/unten) bleibt");
        assert!(d.edges.is_empty());
    }

    #[test]
    fn missing_fields_get_defaults_and_broken_json_is_empty() {
        let c = conn();
        c.execute("INSERT INTO strategies (title, doc) VALUES ('Alt', ?1)", params![r#"{"nodes":[{"id":"n1","shape":"card","x":1,"y":2,"w":210,"h":78}],"edges":[]}"#]).unwrap();
        c.execute("INSERT INTO strategies (title, doc) VALUES ('Kaputt', 'kein json')", []).unwrap();
        let list = list_diagrams(&c).unwrap();
        let alt = list.iter().find(|d| d.title == "Alt").unwrap();
        assert_eq!((alt.nodes[0].title.as_str(), alt.nodes[0].color.as_str()), ("", ""));
        let kaputt = list.iter().find(|d| d.title == "Kaputt").unwrap();
        assert!(kaputt.nodes.is_empty());
    }

    #[test]
    fn rename_duplicate_and_delete() {
        let c = conn();
        let id = create_diagram(&c, "Org").unwrap();
        save_diagram(&c, id, Doc { nodes: vec![node("a", "A")], edges: vec![] }).unwrap();
        rename_diagram(&c, id, "Organigramm").unwrap();
        assert!(rename_diagram(&c, 999, "X").is_err());

        let copy = duplicate_diagram(&c, id).unwrap();
        let list = list_diagrams(&c).unwrap();
        let copied = list.iter().find(|d| d.id == copy).unwrap();
        assert_eq!(copied.title, "Organigramm (Kopie)");
        assert_eq!(copied.nodes.len(), 1);
        assert!(duplicate_diagram(&c, 999).is_err());

        delete_diagram(&c, id).unwrap();
        assert_eq!(list_diagrams(&c).unwrap().len(), 1);
        assert!(delete_diagram(&c, id).is_err());
    }

    fn link(kind: &str, id: Option<i64>, url: &str) -> Option<Link> {
        Some(Link { kind: kind.into(), id, url: url.into() })
    }

    #[test]
    fn links_to_notes_pages_folders_and_addresses_are_stored() {
        let c = conn();
        let id = create_diagram(&c, "S").unwrap();
        let nodes = vec![
            Node { link: link("note", Some(7), "ignoriert"), ..node("a", "Notiz") },
            Node { link: link("doc", Some(3), ""), ..node("b", "Seite") },
            Node { link: link("folder", Some(2), ""), ..node("c", "Ordner") },
            Node { link: link("url", Some(5), "  https://example.com/a?b=1&c=2  "), ..node("d", "Netz") },
            node("e", "Ohne"),
        ];
        save_diagram(&c, id, Doc { nodes, edges: vec![] }).unwrap();
        let got = &list_diagrams(&c).unwrap()[0].nodes;
        assert_eq!(got[0].link, link("note", Some(7), ""), "bei einer Notiz zählt nur die Nummer");
        assert_eq!(got[1].link, link("doc", Some(3), ""));
        assert_eq!(got[2].link, link("folder", Some(2), ""));
        assert_eq!(got[3].link, link("url", None, "https://example.com/a?b=1&c=2"), "bei einer Adresse zählt nur sie, bereinigt");
        assert_eq!(got[4].link, None);
    }

    #[test]
    fn invalid_links_are_refused() {
        let c = conn();
        let id = create_diagram(&c, "S").unwrap();
        let try_link = |l: Option<Link>| save_diagram(&c, id, Doc { nodes: vec![Node { link: l, ..node("a", "x") }], edges: vec![] });
        assert!(try_link(link("blog", Some(1), "")).is_err(), "unbekannte Art");
        assert!(try_link(link("note", None, "")).is_err(), "ohne Ziel");
        assert!(try_link(link("doc", Some(0), "")).is_err(), "Nummer 0");
        assert!(try_link(link("folder", Some(-4), "")).is_err(), "negative Nummer");
        assert!(try_link(link("url", None, "")).is_err(), "leere Adresse");
        assert!(try_link(link("url", None, "https://")).is_err(), "unvollständig");
        assert!(try_link(link("url", None, "ftp://example.com")).is_err(), "andere Art von Adresse");
        assert!(try_link(link("url", None, "file:///C:/Windows/notepad.exe")).is_err(), "keine Dateien");
        assert!(try_link(link("url", None, "javascript:alert(1)")).is_err());
        assert!(try_link(link("url", None, "https://exa mple.com")).is_err(), "Leerzeichen");
        assert!(try_link(link("url", None, &format!("https://x.ch/{}", "a".repeat(MAX_URL)))).is_err(), "zu lang");
        assert!(try_link(link("url", None, "mailto:jemand@example.com")).is_ok());
        assert!(try_link(link("url", None, "HTTP://Example.com")).is_ok(), "Groß- und Kleinschreibung egal");
    }

    #[test]
    fn only_web_and_mail_addresses_may_be_opened() {
        assert_eq!(check_url(" https://example.com/x ").unwrap(), "https://example.com/x");
        assert!(check_url("mailto:a@b.ch").is_ok());
        for bad in ["", "example.com", "C:\\Windows\\notepad.exe", "\\\\server\\freigabe", "file:///etc/passwd", "ms-settings:", "https://a b", "https://a\nb", "http://"] {
            assert!(check_url(bad).is_err(), "{bad:?} muss abgelehnt werden");
        }
    }

    #[test]
    fn diagrams_can_stay_on_this_computer() {
        let c = conn();
        let open = create_diagram(&c, "Offen").unwrap();
        let local = create_diagram_with(&c, "Privat", true).unwrap();
        let flags = |c: &Connection| list_diagrams(c).unwrap().into_iter().map(|d| (d.title, d.local_only)).collect::<std::collections::BTreeMap<_, _>>();
        assert_eq!(flags(&c)["Offen"], false);
        assert_eq!(flags(&c)["Privat"], true);

        let copy = duplicate_diagram(&c, local).unwrap();
        assert!(list_diagrams(&c).unwrap().iter().find(|d| d.id == copy).unwrap().local_only, "eine Kopie bleibt auch lokal");

        let before = list_diagrams(&c).unwrap().into_iter().find(|d| d.id == open).unwrap().updated_at;
        set_local_only(&c, open, true).unwrap();
        let after = list_diagrams(&c).unwrap().into_iter().find(|d| d.id == open).unwrap();
        assert!(after.local_only);
        assert_eq!(after.updated_at, before, "das Umschalten zählt nicht als Bearbeitung");
        assert!(set_local_only(&c, 999, true).is_err());
    }
}
