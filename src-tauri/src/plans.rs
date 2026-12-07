//! Pläne mit Schritten, die die Person und der Assistent gemeinsam abarbeiten. Ein Plan gehört zu einem Projekt des
//! Assistenten und liegt in der Hauptdatenbank, wird also wie alles andere synchronisiert. Anders als Aufgaben haben die
//! Schritte kein Datum: sie bilden einen Weg, der Schritt für Schritt gegangen wird, über mehrere Chats und Tage.
//!
//! Ein Plan ist zuerst ein Entwurf. Die Person sieht ihn durch, ändert ihn und startet ihn. Danach ist höchstens ein Schritt
//! aktiv; ist er erledigt, wartet der Plan auf die Person, bevor der nächste beginnt.

use rusqlite::{params, Connection, Row};
use serde::{Deserialize, Serialize};

pub const MAX_PLANS_PER_PROJECT: i64 = 30;
pub const MAX_STEPS: usize = 20;
const MAX_TITLE: usize = 120;
const MAX_GOAL: usize = 600;
const MAX_DETAIL: usize = 800;
const MAX_CRITERION: usize = 300;
const MAX_RESULT: usize = 600;

pub const DRAFT: &str = "draft";
pub const ACTIVE: &str = "active";
pub const DONE: &str = "done";

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub id: i64,
    pub project_id: i64,
    pub title: String,
    pub goal: String,
    /// "draft", "active" oder "done"
    pub status: String,
    pub created_at: String,
    pub updated_at: String,
    pub steps: Vec<Step>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Step {
    pub id: i64,
    pub plan_id: i64,
    pub position: i64,
    pub title: String,
    /// Was in diesem Schritt geschieht
    pub detail: String,
    /// Woran man erkennt, dass der Schritt erledigt ist
    pub criterion: String,
    /// "open", "active", "done" oder "skipped"
    pub status: String,
    /// Was beim Erledigen herauskam (kurz); der nächste Schritt baut darauf auf
    pub result: String,
    pub completed_at: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StepInput {
    pub title: String,
    #[serde(default)]
    pub detail: String,
    #[serde(default)]
    pub criterion: String,
}

fn db_err(e: rusqlite::Error) -> String {
    e.to_string()
}

fn clean(text: &str, max: usize, what: &str) -> Result<String, String> {
    let text = text.trim();
    if text.chars().count() > max {
        return Err(format!("{what} darf höchstens {max} Zeichen lang sein."));
    }
    Ok(text.to_string())
}

fn clean_step(input: &StepInput) -> Result<StepInput, String> {
    let title = clean(&input.title, MAX_TITLE, "Der Titel eines Schritts")?;
    if title.is_empty() {
        return Err("Jeder Schritt braucht einen Titel.".into());
    }
    Ok(StepInput { title, detail: clean(&input.detail, MAX_DETAIL, "Die Beschreibung eines Schritts")?, criterion: clean(&input.criterion, MAX_CRITERION, "Das Erledigt-Kriterium")? })
}

fn row_to_step(row: &Row) -> rusqlite::Result<Step> {
    Ok(Step { id: row.get(0)?, plan_id: row.get(1)?, position: row.get(2)?, title: row.get(3)?, detail: row.get(4)?, criterion: row.get(5)?, status: row.get(6)?, result: row.get(7)?, completed_at: row.get(8)? })
}

const STEP_COLUMNS: &str = "id, plan_id, position, title, detail, criterion, status, result, completed_at";

fn steps_of(conn: &Connection, plan_id: i64) -> Result<Vec<Step>, String> {
    let mut stmt = conn.prepare(&format!("SELECT {STEP_COLUMNS} FROM plan_steps WHERE plan_id = ?1 ORDER BY position, id")).map_err(db_err)?;
    let rows = stmt.query_map(params![plan_id], row_to_step).map_err(db_err)?;
    rows.collect::<Result<_, _>>().map_err(db_err)
}

fn row_to_plan(row: &Row) -> rusqlite::Result<Plan> {
    Ok(Plan { id: row.get(0)?, project_id: row.get(1)?, title: row.get(2)?, goal: row.get(3)?, status: row.get(4)?, created_at: row.get(5)?, updated_at: row.get(6)?, steps: Vec::new() })
}

const PLAN_COLUMNS: &str = "id, project_id, title, goal, status, created_at, updated_at";

pub fn get(conn: &Connection, id: i64) -> Result<Plan, String> {
    let mut plan = conn.query_row(&format!("SELECT {PLAN_COLUMNS} FROM plans WHERE id = ?1"), params![id], row_to_plan).map_err(|_| "Plan nicht gefunden.".to_string())?;
    plan.steps = steps_of(conn, id)?;
    Ok(plan)
}

/// Die Pläne eines Projekts: laufende zuerst, dann Entwürfe, dann abgeschlossene; innerhalb davon die neuesten oben.
pub fn list(conn: &Connection, project_id: i64) -> Result<Vec<Plan>, String> {
    let mut stmt = conn
        .prepare(&format!("SELECT {PLAN_COLUMNS} FROM plans WHERE project_id = ?1 ORDER BY CASE status WHEN 'active' THEN 0 WHEN 'draft' THEN 1 ELSE 2 END, id DESC"))
        .map_err(db_err)?;
    let rows = stmt.query_map(params![project_id], row_to_plan).map_err(db_err)?;
    let mut plans: Vec<Plan> = rows.collect::<Result<_, _>>().map_err(db_err)?;
    for plan in &mut plans {
        plan.steps = steps_of(conn, plan.id)?;
    }
    Ok(plans)
}

/// Der Plan, zu dem ein Schritt gehört.
pub fn plan_of_step(conn: &Connection, step_id: i64) -> Result<Plan, String> {
    let plan_id: i64 = conn.query_row("SELECT plan_id FROM plan_steps WHERE id = ?1", params![step_id], |r| r.get(0)).map_err(|_| "Schritt nicht gefunden.".to_string())?;
    get(conn, plan_id)
}

fn touch(conn: &Connection, plan_id: i64) -> Result<(), String> {
    conn.execute("UPDATE plans SET updated_at = datetime('now') WHERE id = ?1", params![plan_id]).map_err(db_err)?;
    Ok(())
}

fn renumber(conn: &Connection, plan_id: i64) -> Result<(), String> {
    let ids: Vec<i64> = {
        let mut stmt = conn.prepare("SELECT id FROM plan_steps WHERE plan_id = ?1 ORDER BY position, id").map_err(db_err)?;
        let rows = stmt.query_map(params![plan_id], |r| r.get(0)).map_err(db_err)?;
        rows.collect::<Result<_, _>>().map_err(db_err)?
    };
    for (i, id) in ids.into_iter().enumerate() {
        conn.execute("UPDATE plan_steps SET position = ?1 WHERE id = ?2", params![i as i64, id]).map_err(db_err)?;
    }
    Ok(())
}

/// Ein laufender Plan ist abgeschlossen, wenn alle Schritte erledigt oder übersprungen sind; kommt etwas Offenes dazu,
/// läuft er wieder. Entwürfe bleiben Entwürfe.
fn settle(conn: &Connection, plan_id: i64) -> Result<(), String> {
    let status: String = conn.query_row("SELECT status FROM plans WHERE id = ?1", params![plan_id], |r| r.get(0)).map_err(db_err)?;
    if status == DRAFT {
        return Ok(());
    }
    let (total, finished): (i64, i64) = conn
        .query_row("SELECT COUNT(*), COALESCE(SUM(status IN ('done', 'skipped')), 0) FROM plan_steps WHERE plan_id = ?1", params![plan_id], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(db_err)?;
    let wanted = if total > 0 && finished == total { DONE } else { ACTIVE };
    if wanted != status {
        conn.execute("UPDATE plans SET status = ?1 WHERE id = ?2", params![wanted, plan_id]).map_err(db_err)?;
    }
    Ok(())
}

/// Legt einen Plan als Entwurf an.
pub fn create(conn: &Connection, project_id: i64, title: &str, goal: &str, steps: &[StepInput]) -> Result<Plan, String> {
    conn.query_row("SELECT 1 FROM assistant_projects WHERE id = ?1", params![project_id], |_| Ok(())).map_err(|_| "Projekt nicht gefunden.".to_string())?;
    let title = clean(title, MAX_TITLE, "Der Titel")?;
    if title.is_empty() {
        return Err("Der Plan braucht einen Titel.".into());
    }
    let goal = clean(goal, MAX_GOAL, "Das Ziel")?;
    if steps.is_empty() || steps.len() > MAX_STEPS {
        return Err(format!("Ein Plan hat 1 bis {MAX_STEPS} Schritte."));
    }
    let steps: Vec<StepInput> = steps.iter().map(clean_step).collect::<Result<_, _>>()?;
    let count: i64 = conn.query_row("SELECT COUNT(*) FROM plans WHERE project_id = ?1", params![project_id], |r| r.get(0)).map_err(db_err)?;
    if count >= MAX_PLANS_PER_PROJECT {
        return Err(format!("Ein Projekt hat höchstens {MAX_PLANS_PER_PROJECT} Pläne. Lösche einen alten."));
    }
    conn.execute("INSERT INTO plans (project_id, title, goal) VALUES (?1, ?2, ?3)", params![project_id, title, goal]).map_err(db_err)?;
    let id = conn.last_insert_rowid();
    for (i, step) in steps.iter().enumerate() {
        conn.execute("INSERT INTO plan_steps (plan_id, position, title, detail, criterion) VALUES (?1, ?2, ?3, ?4, ?5)", params![id, i as i64, step.title, step.detail, step.criterion]).map_err(db_err)?;
    }
    get(conn, id)
}

pub fn update(conn: &Connection, id: i64, title: &str, goal: &str) -> Result<Plan, String> {
    get(conn, id)?;
    let title = clean(title, MAX_TITLE, "Der Titel")?;
    if title.is_empty() {
        return Err("Der Plan braucht einen Titel.".into());
    }
    let goal = clean(goal, MAX_GOAL, "Das Ziel")?;
    conn.execute("UPDATE plans SET title = ?1, goal = ?2, updated_at = datetime('now') WHERE id = ?3", params![title, goal, id]).map_err(db_err)?;
    get(conn, id)
}

/// Aus dem Entwurf wird ein laufender Plan. Noch ist kein Schritt aktiv: der erste beginnt, wenn die Person es will.
pub fn start(conn: &Connection, id: i64) -> Result<Plan, String> {
    let plan = get(conn, id)?;
    match plan.status.as_str() {
        ACTIVE => return Ok(plan),
        DONE => return Err("Der Plan ist schon abgeschlossen.".into()),
        _ => {}
    }
    if plan.steps.is_empty() {
        return Err("Ein Plan braucht mindestens einen Schritt.".into());
    }
    conn.execute("UPDATE plans SET status = 'active', updated_at = datetime('now') WHERE id = ?1", params![id]).map_err(db_err)?;
    get(conn, id)
}

pub fn delete(conn: &Connection, id: i64) -> Result<(), String> {
    if conn.execute("DELETE FROM plans WHERE id = ?1", params![id]).map_err(db_err)? == 0 {
        return Err("Plan nicht gefunden.".into());
    }
    Ok(())
}

/// Fügt einen Schritt ein: nach `after` (der Schritt davor), sonst ans Ende.
pub fn add_step(conn: &Connection, plan_id: i64, after: Option<i64>, input: &StepInput) -> Result<Plan, String> {
    let plan = get(conn, plan_id)?;
    if plan.steps.len() >= MAX_STEPS {
        return Err(format!("Ein Plan hat höchstens {MAX_STEPS} Schritte."));
    }
    let step = clean_step(input)?;
    let position = match after {
        Some(id) => plan.steps.iter().find(|s| s.id == id).map(|s| s.position + 1).ok_or("Der Schritt davor gehört nicht zu diesem Plan.")?,
        None => plan.steps.len() as i64,
    };
    conn.execute("UPDATE plan_steps SET position = position + 1 WHERE plan_id = ?1 AND position >= ?2", params![plan_id, position]).map_err(db_err)?;
    conn.execute("INSERT INTO plan_steps (plan_id, position, title, detail, criterion) VALUES (?1, ?2, ?3, ?4, ?5)", params![plan_id, position, step.title, step.detail, step.criterion]).map_err(db_err)?;
    renumber(conn, plan_id)?;
    settle(conn, plan_id)?;
    touch(conn, plan_id)?;
    get(conn, plan_id)
}

pub fn update_step(conn: &Connection, step_id: i64, input: &StepInput) -> Result<Plan, String> {
    let plan = plan_of_step(conn, step_id)?;
    let step = clean_step(input)?;
    conn.execute("UPDATE plan_steps SET title = ?1, detail = ?2, criterion = ?3 WHERE id = ?4", params![step.title, step.detail, step.criterion, step_id]).map_err(db_err)?;
    touch(conn, plan.id)?;
    get(conn, plan.id)
}

pub fn delete_step(conn: &Connection, step_id: i64) -> Result<Plan, String> {
    let plan = plan_of_step(conn, step_id)?;
    if plan.steps.len() <= 1 {
        return Err("Ein Plan braucht mindestens einen Schritt. Lösche stattdessen den Plan.".into());
    }
    conn.execute("DELETE FROM plan_steps WHERE id = ?1", params![step_id]).map_err(db_err)?;
    renumber(conn, plan.id)?;
    settle(conn, plan.id)?;
    touch(conn, plan.id)?;
    get(conn, plan.id)
}

/// Schiebt einen Schritt um eine Stelle nach oben (`delta` = -1) oder unten (1).
pub fn move_step(conn: &Connection, step_id: i64, delta: i64) -> Result<Plan, String> {
    let plan = plan_of_step(conn, step_id)?;
    let index = plan.steps.iter().position(|s| s.id == step_id).ok_or("Schritt nicht gefunden.")?;
    let target = index as i64 + delta.signum();
    if target < 0 || target >= plan.steps.len() as i64 {
        return Ok(plan);
    }
    let other = plan.steps[target as usize].id;
    conn.execute("UPDATE plan_steps SET position = ?1 WHERE id = ?2", params![target, step_id]).map_err(db_err)?;
    conn.execute("UPDATE plan_steps SET position = ?1 WHERE id = ?2", params![index as i64, other]).map_err(db_err)?;
    touch(conn, plan.id)?;
    get(conn, plan.id)
}

/// Setzt den Stand eines Schritts. `active` gilt für höchstens einen Schritt: der bisherige wird wieder offen. Ein Entwurf
/// kennt noch keinen Fortschritt. `result` hält fest, was herauskam (nur bei erledigt und übersprungen).
pub fn set_step_status(conn: &Connection, step_id: i64, status: &str, result: &str) -> Result<Plan, String> {
    let plan = plan_of_step(conn, step_id)?;
    if plan.status == DRAFT {
        return Err("Der Plan ist noch ein Entwurf. Die Person startet ihn zuerst.".into());
    }
    if !["open", "active", "done", "skipped"].contains(&status) {
        return Err(format!("Den Stand „{status}“ gibt es nicht. Erlaubt: open, active, done, skipped."));
    }
    let result = clean(result, MAX_RESULT, "Das Ergebnis")?;
    if status == "active" {
        conn.execute("UPDATE plan_steps SET status = 'open' WHERE plan_id = ?1 AND status = 'active'", params![plan.id]).map_err(db_err)?;
    }
    let finished = status == "done" || status == "skipped";
    // Beim Wiederöffnen bleibt ein früheres Ergebnis stehen: es ist noch nützlich
    let keep_result = status == "open" || status == "active";
    conn.execute(
        "UPDATE plan_steps SET status = ?1, result = CASE WHEN ?2 THEN result ELSE ?3 END, completed_at = CASE WHEN ?4 THEN datetime('now') ELSE NULL END WHERE id = ?5",
        params![status, keep_result, result, finished, step_id],
    )
    .map_err(db_err)?;
    settle(conn, plan.id)?;
    touch(conn, plan.id)?;
    get(conn, plan.id)
}

/// Der Schritt, an dem es weitergeht: der aktive, sonst der erste offene.
pub fn current_step(plan: &Plan) -> Option<&Step> {
    plan.steps.iter().find(|s| s.status == "active").or_else(|| plan.steps.iter().find(|s| s.status == "open"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;

    fn conn() -> Connection {
        let c = Connection::open_in_memory().unwrap();
        db::init(&c).unwrap();
        c.execute("INSERT INTO assistant_projects (name) VALUES ('Studium')", []).unwrap();
        c
    }

    fn step(title: &str) -> StepInput {
        StepInput { title: title.into(), detail: format!("{title}: Aufgabe"), criterion: format!("{title}: erledigt") }
    }

    fn sample(c: &Connection) -> Plan {
        create(c, 1, " Python lernen ", "Daten auswerten können", &[step("Grundlagen"), step("Listen"), step("Pandas")]).unwrap()
    }

    fn statuses(p: &Plan) -> Vec<&str> {
        p.steps.iter().map(|s| s.status.as_str()).collect()
    }

    #[test]
    fn a_plan_starts_as_a_draft_with_numbered_steps() {
        let c = conn();
        let p = sample(&c);
        assert_eq!((p.title.as_str(), p.goal.as_str(), p.status.as_str()), ("Python lernen", "Daten auswerten können", "draft"));
        assert_eq!(p.steps.iter().map(|s| (s.position, s.title.as_str())).collect::<Vec<_>>(), [(0, "Grundlagen"), (1, "Listen"), (2, "Pandas")]);
        assert_eq!(statuses(&p), ["open", "open", "open"]);
        assert_eq!(list(&c, 1).unwrap(), [p.clone()]);
        assert!(list(&c, 2).unwrap().is_empty());
        // Ein Entwurf kennt noch keinen Fortschritt
        assert!(set_step_status(&c, p.steps[0].id, "active", "").unwrap_err().contains("Entwurf"));
    }

    #[test]
    fn plans_are_checked_on_creation() {
        let c = conn();
        assert!(create(&c, 99, "A", "", &[step("x")]).unwrap_err().contains("Projekt"));
        assert!(create(&c, 1, "  ", "", &[step("x")]).unwrap_err().contains("Titel"));
        assert!(create(&c, 1, "A", "", &[]).unwrap_err().contains("1 bis"));
        assert!(create(&c, 1, "A", "", &vec![step("x"); MAX_STEPS + 1]).unwrap_err().contains("1 bis"));
        assert!(create(&c, 1, "A", "", &[StepInput { title: " ".into(), ..Default::default() }]).unwrap_err().contains("Titel"));
        assert!(create(&c, 1, "A", &"g".repeat(MAX_GOAL + 1), &[step("x")]).unwrap_err().contains("höchstens"));
        assert_eq!(list(&c, 1).unwrap().len(), 0, "nichts bleibt halb angelegt");
        for i in 0..MAX_PLANS_PER_PROJECT {
            create(&c, 1, &format!("P{i}"), "", &[step("x")]).unwrap();
        }
        assert!(create(&c, 1, "Zu viel", "", &[step("x")]).unwrap_err().contains("höchstens"));
    }

    #[test]
    fn steps_are_worked_one_at_a_time_and_the_plan_finishes_by_itself() {
        let c = conn();
        let p = sample(&c);
        let ids: Vec<i64> = p.steps.iter().map(|s| s.id).collect();
        let p = start(&c, p.id).unwrap();
        assert_eq!(p.status, "active");
        assert_eq!(statuses(&p), ["open", "open", "open"], "der erste Schritt beginnt erst, wenn die Person es will");
        assert_eq!(current_step(&p).unwrap().id, ids[0]);

        let p = set_step_status(&c, ids[0], "active", "").unwrap();
        assert_eq!(statuses(&p), ["active", "open", "open"]);
        // Ein anderer Schritt wird aktiv: der bisherige wird wieder offen
        let p = set_step_status(&c, ids[1], "active", "").unwrap();
        assert_eq!(statuses(&p), ["open", "active", "open"]);

        let p = set_step_status(&c, ids[1], "done", "  Listen verstanden.  ").unwrap();
        assert_eq!((p.steps[1].status.as_str(), p.steps[1].result.as_str()), ("done", "Listen verstanden."));
        assert!(p.steps[1].completed_at.is_some());
        assert_eq!(current_step(&p).unwrap().id, ids[0], "weiter geht es beim ersten offenen Schritt");

        let p = set_step_status(&c, ids[0], "done", "Grundlagen sitzen.").unwrap();
        assert_eq!(p.status, "active");
        let p = set_step_status(&c, ids[2], "skipped", "Brauche ich nicht.").unwrap();
        assert_eq!(p.status, "done", "alle erledigt oder übersprungen: der Plan ist abgeschlossen");
        assert!(current_step(&p).is_none());

        // Wer einen Schritt wieder öffnet, setzt den Plan fort; das Ergebnis bleibt stehen
        let p = set_step_status(&c, ids[1], "open", "").unwrap();
        assert_eq!(p.status, "active");
        assert_eq!((p.steps[1].status.as_str(), p.steps[1].result.as_str(), p.steps[1].completed_at.is_none()), ("open", "Listen verstanden.", true));
        assert!(set_step_status(&c, ids[1], "kaputt", "").unwrap_err().contains("gibt es nicht"));
        assert!(set_step_status(&c, 999, "done", "").unwrap_err().contains("nicht gefunden"));
    }

    #[test]
    fn steps_are_added_edited_moved_and_deleted() {
        let c = conn();
        let p = sample(&c);
        let ids: Vec<i64> = p.steps.iter().map(|s| s.id).collect();

        let p = add_step(&c, p.id, Some(ids[0]), &step("Übungen")).unwrap();
        assert_eq!(p.steps.iter().map(|s| s.title.as_str()).collect::<Vec<_>>(), ["Grundlagen", "Übungen", "Listen", "Pandas"]);
        let p = add_step(&c, p.id, None, &step("Projekt")).unwrap();
        assert_eq!(p.steps.last().unwrap().title, "Projekt");
        assert!(add_step(&c, p.id, Some(12345), &step("x")).unwrap_err().contains("gehört nicht"));

        let p = update_step(&c, ids[1], &StepInput { title: "Listen und Tupel".into(), detail: "neu".into(), criterion: String::new() }).unwrap();
        assert_eq!(p.steps.iter().find(|s| s.id == ids[1]).unwrap().title, "Listen und Tupel");

        let p = move_step(&c, ids[2], -1).unwrap();
        assert_eq!(p.steps.iter().map(|s| s.title.as_str()).collect::<Vec<_>>(), ["Grundlagen", "Übungen", "Pandas", "Listen und Tupel", "Projekt"]);
        assert_eq!(move_step(&c, ids[0], -1).unwrap().steps[0].id, ids[0], "über den Rand hinaus ändert nichts");

        let p = delete_step(&c, ids[2]).unwrap();
        assert_eq!(p.steps.len(), 4);
        assert_eq!(p.steps.iter().map(|s| s.position).collect::<Vec<_>>(), [0, 1, 2, 3], "die Reihenfolge bleibt lückenlos");

        let single = create(&c, 1, "Klein", "", &[step("Einziger")]).unwrap();
        assert!(delete_step(&c, single.steps[0].id).unwrap_err().contains("mindestens"));
        for _ in 0..(MAX_STEPS - 1) {
            add_step(&c, single.id, None, &step("mehr")).unwrap();
        }
        assert!(add_step(&c, single.id, None, &step("zu viel")).unwrap_err().contains("höchstens"));
    }

    #[test]
    fn a_new_step_reopens_a_finished_plan() {
        let c = conn();
        let p = create(&c, 1, "Kurz", "", &[step("Eins")]).unwrap();
        start(&c, p.id).unwrap();
        let done = set_step_status(&c, p.steps[0].id, "done", "ok").unwrap();
        assert_eq!(done.status, "done");
        assert!(start(&c, p.id).unwrap_err().contains("abgeschlossen"));
        let again = add_step(&c, p.id, None, &step("Zwei")).unwrap();
        assert_eq!(again.status, "active");
        // Im Entwurf ändert Hinzufügen den Status nicht
        let draft = create(&c, 1, "Entwurf", "", &[step("A")]).unwrap();
        assert_eq!(add_step(&c, draft.id, None, &step("B")).unwrap().status, "draft");
    }

    #[test]
    fn plans_are_renamed_ordered_and_deleted_with_their_project() {
        let c = conn();
        let a = sample(&c);
        let b = create(&c, 1, "Zweiter", "", &[step("x")]).unwrap();
        start(&c, b.id).unwrap();
        assert_eq!(list(&c, 1).unwrap().iter().map(|p| p.id).collect::<Vec<_>>(), [b.id, a.id], "laufende Pläne vor Entwürfen");
        let renamed = update(&c, a.id, " Neu ", "Anderes Ziel").unwrap();
        assert_eq!((renamed.title.as_str(), renamed.goal.as_str()), ("Neu", "Anderes Ziel"));
        assert!(update(&c, a.id, "", "").unwrap_err().contains("Titel"));
        assert!(update(&c, 999, "x", "").unwrap_err().contains("nicht gefunden"));
        assert!(start(&c, 999).is_err());

        delete(&c, b.id).unwrap();
        assert!(delete(&c, b.id).is_err());
        let steps: i64 = c.query_row("SELECT COUNT(*) FROM plan_steps WHERE plan_id = ?1", [b.id], |r| r.get(0)).unwrap();
        assert_eq!(steps, 0, "die Schritte gehen mit dem Plan");

        crate::projects::delete(&c, 1).unwrap();
        let left: i64 = c.query_row("SELECT COUNT(*) FROM plans", [], |r| r.get(0)).unwrap();
        assert_eq!(left, 0, "mit dem Projekt gehen seine Pläne");
    }
}
