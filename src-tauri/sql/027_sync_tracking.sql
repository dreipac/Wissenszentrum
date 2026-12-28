-- GENERIERT aus `track.rs` (TABLES_V27), nicht von Hand ändern. Neu erzeugen: UPDATE_SYNC_SQL=1 cargo test sync_sql_file
-- Warteschlange für den Abgleich mit Supabase (siehe Kopf von track.rs).
CREATE TABLE sync_flag (applying INTEGER NOT NULL DEFAULT 0);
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
CREATE TRIGGER sync_buckets_ins AFTER INSERT ON buckets WHEN (SELECT applying FROM sync_flag) = 0
BEGIN
  INSERT INTO sync_map (tbl, local_key, uid) SELECT 'buckets', CAST(NEW."id" AS TEXT), lower(hex(randomblob(4)) || '-' || hex(randomblob(2)) || '-4' || substr(hex(randomblob(2)), 2) || '-' || substr('89ab', abs(random()) % 4 + 1, 1) || substr(hex(randomblob(2)), 2) || '-' || hex(randomblob(6)))
    WHERE NOT EXISTS (SELECT 1 FROM sync_map WHERE tbl = 'buckets' AND local_key = CAST(NEW."id" AS TEXT));
  DELETE FROM sync_dirty WHERE tbl = 'buckets' AND local_key = CAST(NEW."id" AS TEXT);
  INSERT INTO sync_dirty (tbl, local_key, op) VALUES ('buckets', CAST(NEW."id" AS TEXT), 'upsert');
END;
CREATE TRIGGER sync_buckets_upd AFTER UPDATE ON buckets WHEN (SELECT applying FROM sync_flag) = 0
BEGIN
  INSERT INTO sync_map (tbl, local_key, uid) SELECT 'buckets', CAST(NEW."id" AS TEXT), lower(hex(randomblob(4)) || '-' || hex(randomblob(2)) || '-4' || substr(hex(randomblob(2)), 2) || '-' || substr('89ab', abs(random()) % 4 + 1, 1) || substr(hex(randomblob(2)), 2) || '-' || hex(randomblob(6)))
    WHERE NOT EXISTS (SELECT 1 FROM sync_map WHERE tbl = 'buckets' AND local_key = CAST(NEW."id" AS TEXT));
  DELETE FROM sync_dirty WHERE tbl = 'buckets' AND local_key = CAST(NEW."id" AS TEXT);
  INSERT INTO sync_dirty (tbl, local_key, op) VALUES ('buckets', CAST(NEW."id" AS TEXT), 'upsert');
END;
CREATE TRIGGER sync_buckets_del AFTER DELETE ON buckets WHEN (SELECT applying FROM sync_flag) = 0
BEGIN
  DELETE FROM sync_dirty WHERE tbl = 'buckets' AND local_key = CAST(OLD."id" AS TEXT);
  INSERT INTO sync_dirty (tbl, local_key, op) VALUES ('buckets', CAST(OLD."id" AS TEXT), 'delete');
END;
CREATE TRIGGER sync_events_ins AFTER INSERT ON events WHEN (SELECT applying FROM sync_flag) = 0
BEGIN
  INSERT INTO sync_map (tbl, local_key, uid) SELECT 'events', CAST(NEW."id" AS TEXT), lower(hex(randomblob(4)) || '-' || hex(randomblob(2)) || '-4' || substr(hex(randomblob(2)), 2) || '-' || substr('89ab', abs(random()) % 4 + 1, 1) || substr(hex(randomblob(2)), 2) || '-' || hex(randomblob(6)))
    WHERE NOT EXISTS (SELECT 1 FROM sync_map WHERE tbl = 'events' AND local_key = CAST(NEW."id" AS TEXT));
  DELETE FROM sync_dirty WHERE tbl = 'events' AND local_key = CAST(NEW."id" AS TEXT);
  INSERT INTO sync_dirty (tbl, local_key, op) VALUES ('events', CAST(NEW."id" AS TEXT), 'upsert');
END;
CREATE TRIGGER sync_events_upd AFTER UPDATE ON events WHEN (SELECT applying FROM sync_flag) = 0
BEGIN
  INSERT INTO sync_map (tbl, local_key, uid) SELECT 'events', CAST(NEW."id" AS TEXT), lower(hex(randomblob(4)) || '-' || hex(randomblob(2)) || '-4' || substr(hex(randomblob(2)), 2) || '-' || substr('89ab', abs(random()) % 4 + 1, 1) || substr(hex(randomblob(2)), 2) || '-' || hex(randomblob(6)))
    WHERE NOT EXISTS (SELECT 1 FROM sync_map WHERE tbl = 'events' AND local_key = CAST(NEW."id" AS TEXT));
  DELETE FROM sync_dirty WHERE tbl = 'events' AND local_key = CAST(NEW."id" AS TEXT);
  INSERT INTO sync_dirty (tbl, local_key, op) VALUES ('events', CAST(NEW."id" AS TEXT), 'upsert');
END;
CREATE TRIGGER sync_events_del AFTER DELETE ON events WHEN (SELECT applying FROM sync_flag) = 0
BEGIN
  DELETE FROM sync_dirty WHERE tbl = 'events' AND local_key = CAST(OLD."id" AS TEXT);
  INSERT INTO sync_dirty (tbl, local_key, op) VALUES ('events', CAST(OLD."id" AS TEXT), 'delete');
END;
CREATE TRIGGER sync_tasks_ins AFTER INSERT ON tasks WHEN (SELECT applying FROM sync_flag) = 0
BEGIN
  INSERT INTO sync_map (tbl, local_key, uid) SELECT 'tasks', CAST(NEW."id" AS TEXT), lower(hex(randomblob(4)) || '-' || hex(randomblob(2)) || '-4' || substr(hex(randomblob(2)), 2) || '-' || substr('89ab', abs(random()) % 4 + 1, 1) || substr(hex(randomblob(2)), 2) || '-' || hex(randomblob(6)))
    WHERE NOT EXISTS (SELECT 1 FROM sync_map WHERE tbl = 'tasks' AND local_key = CAST(NEW."id" AS TEXT));
  DELETE FROM sync_dirty WHERE tbl = 'tasks' AND local_key = CAST(NEW."id" AS TEXT);
  INSERT INTO sync_dirty (tbl, local_key, op) VALUES ('tasks', CAST(NEW."id" AS TEXT), 'upsert');
END;
CREATE TRIGGER sync_tasks_upd AFTER UPDATE ON tasks WHEN (SELECT applying FROM sync_flag) = 0
BEGIN
  INSERT INTO sync_map (tbl, local_key, uid) SELECT 'tasks', CAST(NEW."id" AS TEXT), lower(hex(randomblob(4)) || '-' || hex(randomblob(2)) || '-4' || substr(hex(randomblob(2)), 2) || '-' || substr('89ab', abs(random()) % 4 + 1, 1) || substr(hex(randomblob(2)), 2) || '-' || hex(randomblob(6)))
    WHERE NOT EXISTS (SELECT 1 FROM sync_map WHERE tbl = 'tasks' AND local_key = CAST(NEW."id" AS TEXT));
  DELETE FROM sync_dirty WHERE tbl = 'tasks' AND local_key = CAST(NEW."id" AS TEXT);
  INSERT INTO sync_dirty (tbl, local_key, op) VALUES ('tasks', CAST(NEW."id" AS TEXT), 'upsert');
END;
CREATE TRIGGER sync_tasks_del AFTER DELETE ON tasks WHEN (SELECT applying FROM sync_flag) = 0
BEGIN
  DELETE FROM sync_dirty WHERE tbl = 'tasks' AND local_key = CAST(OLD."id" AS TEXT);
  INSERT INTO sync_dirty (tbl, local_key, op) VALUES ('tasks', CAST(OLD."id" AS TEXT), 'delete');
END;
CREATE TRIGGER sync_subtasks_ins AFTER INSERT ON subtasks WHEN (SELECT applying FROM sync_flag) = 0
BEGIN
  INSERT INTO sync_map (tbl, local_key, uid) SELECT 'subtasks', CAST(NEW."id" AS TEXT), lower(hex(randomblob(4)) || '-' || hex(randomblob(2)) || '-4' || substr(hex(randomblob(2)), 2) || '-' || substr('89ab', abs(random()) % 4 + 1, 1) || substr(hex(randomblob(2)), 2) || '-' || hex(randomblob(6)))
    WHERE NOT EXISTS (SELECT 1 FROM sync_map WHERE tbl = 'subtasks' AND local_key = CAST(NEW."id" AS TEXT));
  DELETE FROM sync_dirty WHERE tbl = 'subtasks' AND local_key = CAST(NEW."id" AS TEXT);
  INSERT INTO sync_dirty (tbl, local_key, op) VALUES ('subtasks', CAST(NEW."id" AS TEXT), 'upsert');
END;
CREATE TRIGGER sync_subtasks_upd AFTER UPDATE ON subtasks WHEN (SELECT applying FROM sync_flag) = 0
BEGIN
  INSERT INTO sync_map (tbl, local_key, uid) SELECT 'subtasks', CAST(NEW."id" AS TEXT), lower(hex(randomblob(4)) || '-' || hex(randomblob(2)) || '-4' || substr(hex(randomblob(2)), 2) || '-' || substr('89ab', abs(random()) % 4 + 1, 1) || substr(hex(randomblob(2)), 2) || '-' || hex(randomblob(6)))
    WHERE NOT EXISTS (SELECT 1 FROM sync_map WHERE tbl = 'subtasks' AND local_key = CAST(NEW."id" AS TEXT));
  DELETE FROM sync_dirty WHERE tbl = 'subtasks' AND local_key = CAST(NEW."id" AS TEXT);
  INSERT INTO sync_dirty (tbl, local_key, op) VALUES ('subtasks', CAST(NEW."id" AS TEXT), 'upsert');
END;
CREATE TRIGGER sync_subtasks_del AFTER DELETE ON subtasks WHEN (SELECT applying FROM sync_flag) = 0
BEGIN
  DELETE FROM sync_dirty WHERE tbl = 'subtasks' AND local_key = CAST(OLD."id" AS TEXT);
  INSERT INTO sync_dirty (tbl, local_key, op) VALUES ('subtasks', CAST(OLD."id" AS TEXT), 'delete');
END;
CREATE TRIGGER sync_notes_ins AFTER INSERT ON notes WHEN (SELECT applying FROM sync_flag) = 0
BEGIN
  INSERT INTO sync_map (tbl, local_key, uid) SELECT 'notes', CAST(NEW."id" AS TEXT), lower(hex(randomblob(4)) || '-' || hex(randomblob(2)) || '-4' || substr(hex(randomblob(2)), 2) || '-' || substr('89ab', abs(random()) % 4 + 1, 1) || substr(hex(randomblob(2)), 2) || '-' || hex(randomblob(6)))
    WHERE NOT EXISTS (SELECT 1 FROM sync_map WHERE tbl = 'notes' AND local_key = CAST(NEW."id" AS TEXT));
  DELETE FROM sync_dirty WHERE tbl = 'notes' AND local_key = CAST(NEW."id" AS TEXT);
  INSERT INTO sync_dirty (tbl, local_key, op) VALUES ('notes', CAST(NEW."id" AS TEXT), 'upsert');
END;
CREATE TRIGGER sync_notes_upd AFTER UPDATE ON notes WHEN (SELECT applying FROM sync_flag) = 0
BEGIN
  INSERT INTO sync_map (tbl, local_key, uid) SELECT 'notes', CAST(NEW."id" AS TEXT), lower(hex(randomblob(4)) || '-' || hex(randomblob(2)) || '-4' || substr(hex(randomblob(2)), 2) || '-' || substr('89ab', abs(random()) % 4 + 1, 1) || substr(hex(randomblob(2)), 2) || '-' || hex(randomblob(6)))
    WHERE NOT EXISTS (SELECT 1 FROM sync_map WHERE tbl = 'notes' AND local_key = CAST(NEW."id" AS TEXT));
  DELETE FROM sync_dirty WHERE tbl = 'notes' AND local_key = CAST(NEW."id" AS TEXT);
  INSERT INTO sync_dirty (tbl, local_key, op) VALUES ('notes', CAST(NEW."id" AS TEXT), 'upsert');
END;
CREATE TRIGGER sync_notes_del AFTER DELETE ON notes WHEN (SELECT applying FROM sync_flag) = 0
BEGIN
  DELETE FROM sync_dirty WHERE tbl = 'notes' AND local_key = CAST(OLD."id" AS TEXT);
  INSERT INTO sync_dirty (tbl, local_key, op) VALUES ('notes', CAST(OLD."id" AS TEXT), 'delete');
END;
CREATE TRIGGER sync_doc_pages_ins AFTER INSERT ON doc_pages WHEN (SELECT applying FROM sync_flag) = 0
BEGIN
  INSERT INTO sync_map (tbl, local_key, uid) SELECT 'doc_pages', CAST(NEW."id" AS TEXT), lower(hex(randomblob(4)) || '-' || hex(randomblob(2)) || '-4' || substr(hex(randomblob(2)), 2) || '-' || substr('89ab', abs(random()) % 4 + 1, 1) || substr(hex(randomblob(2)), 2) || '-' || hex(randomblob(6)))
    WHERE NOT EXISTS (SELECT 1 FROM sync_map WHERE tbl = 'doc_pages' AND local_key = CAST(NEW."id" AS TEXT));
  DELETE FROM sync_dirty WHERE tbl = 'doc_pages' AND local_key = CAST(NEW."id" AS TEXT);
  INSERT INTO sync_dirty (tbl, local_key, op) VALUES ('doc_pages', CAST(NEW."id" AS TEXT), 'upsert');
END;
CREATE TRIGGER sync_doc_pages_upd AFTER UPDATE ON doc_pages WHEN (SELECT applying FROM sync_flag) = 0
BEGIN
  INSERT INTO sync_map (tbl, local_key, uid) SELECT 'doc_pages', CAST(NEW."id" AS TEXT), lower(hex(randomblob(4)) || '-' || hex(randomblob(2)) || '-4' || substr(hex(randomblob(2)), 2) || '-' || substr('89ab', abs(random()) % 4 + 1, 1) || substr(hex(randomblob(2)), 2) || '-' || hex(randomblob(6)))
    WHERE NOT EXISTS (SELECT 1 FROM sync_map WHERE tbl = 'doc_pages' AND local_key = CAST(NEW."id" AS TEXT));
  DELETE FROM sync_dirty WHERE tbl = 'doc_pages' AND local_key = CAST(NEW."id" AS TEXT);
  INSERT INTO sync_dirty (tbl, local_key, op) VALUES ('doc_pages', CAST(NEW."id" AS TEXT), 'upsert');
END;
CREATE TRIGGER sync_doc_pages_del AFTER DELETE ON doc_pages WHEN (SELECT applying FROM sync_flag) = 0
BEGIN
  DELETE FROM sync_dirty WHERE tbl = 'doc_pages' AND local_key = CAST(OLD."id" AS TEXT);
  INSERT INTO sync_dirty (tbl, local_key, op) VALUES ('doc_pages', CAST(OLD."id" AS TEXT), 'delete');
END;
CREATE TRIGGER sync_doc_images_ins AFTER INSERT ON doc_images WHEN (SELECT applying FROM sync_flag) = 0
BEGIN
  INSERT INTO sync_map (tbl, local_key, uid) SELECT 'doc_images', CAST(NEW."id" AS TEXT), lower(hex(randomblob(4)) || '-' || hex(randomblob(2)) || '-4' || substr(hex(randomblob(2)), 2) || '-' || substr('89ab', abs(random()) % 4 + 1, 1) || substr(hex(randomblob(2)), 2) || '-' || hex(randomblob(6)))
    WHERE NOT EXISTS (SELECT 1 FROM sync_map WHERE tbl = 'doc_images' AND local_key = CAST(NEW."id" AS TEXT));
  DELETE FROM sync_dirty WHERE tbl = 'doc_images' AND local_key = CAST(NEW."id" AS TEXT);
  INSERT INTO sync_dirty (tbl, local_key, op) VALUES ('doc_images', CAST(NEW."id" AS TEXT), 'upsert');
END;
CREATE TRIGGER sync_doc_images_upd AFTER UPDATE ON doc_images WHEN (SELECT applying FROM sync_flag) = 0
BEGIN
  INSERT INTO sync_map (tbl, local_key, uid) SELECT 'doc_images', CAST(NEW."id" AS TEXT), lower(hex(randomblob(4)) || '-' || hex(randomblob(2)) || '-4' || substr(hex(randomblob(2)), 2) || '-' || substr('89ab', abs(random()) % 4 + 1, 1) || substr(hex(randomblob(2)), 2) || '-' || hex(randomblob(6)))
    WHERE NOT EXISTS (SELECT 1 FROM sync_map WHERE tbl = 'doc_images' AND local_key = CAST(NEW."id" AS TEXT));
  DELETE FROM sync_dirty WHERE tbl = 'doc_images' AND local_key = CAST(NEW."id" AS TEXT);
  INSERT INTO sync_dirty (tbl, local_key, op) VALUES ('doc_images', CAST(NEW."id" AS TEXT), 'upsert');
END;
CREATE TRIGGER sync_doc_images_del AFTER DELETE ON doc_images WHEN (SELECT applying FROM sync_flag) = 0
BEGIN
  DELETE FROM sync_dirty WHERE tbl = 'doc_images' AND local_key = CAST(OLD."id" AS TEXT);
  INSERT INTO sync_dirty (tbl, local_key, op) VALUES ('doc_images', CAST(OLD."id" AS TEXT), 'delete');
END;
CREATE TRIGGER sync_attachments_ins AFTER INSERT ON attachments WHEN (SELECT applying FROM sync_flag) = 0
BEGIN
  INSERT INTO sync_map (tbl, local_key, uid) SELECT 'attachments', CAST(NEW."id" AS TEXT), lower(hex(randomblob(4)) || '-' || hex(randomblob(2)) || '-4' || substr(hex(randomblob(2)), 2) || '-' || substr('89ab', abs(random()) % 4 + 1, 1) || substr(hex(randomblob(2)), 2) || '-' || hex(randomblob(6)))
    WHERE NOT EXISTS (SELECT 1 FROM sync_map WHERE tbl = 'attachments' AND local_key = CAST(NEW."id" AS TEXT));
  DELETE FROM sync_dirty WHERE tbl = 'attachments' AND local_key = CAST(NEW."id" AS TEXT);
  INSERT INTO sync_dirty (tbl, local_key, op) VALUES ('attachments', CAST(NEW."id" AS TEXT), 'upsert');
END;
CREATE TRIGGER sync_attachments_upd AFTER UPDATE ON attachments WHEN (SELECT applying FROM sync_flag) = 0
BEGIN
  INSERT INTO sync_map (tbl, local_key, uid) SELECT 'attachments', CAST(NEW."id" AS TEXT), lower(hex(randomblob(4)) || '-' || hex(randomblob(2)) || '-4' || substr(hex(randomblob(2)), 2) || '-' || substr('89ab', abs(random()) % 4 + 1, 1) || substr(hex(randomblob(2)), 2) || '-' || hex(randomblob(6)))
    WHERE NOT EXISTS (SELECT 1 FROM sync_map WHERE tbl = 'attachments' AND local_key = CAST(NEW."id" AS TEXT));
  DELETE FROM sync_dirty WHERE tbl = 'attachments' AND local_key = CAST(NEW."id" AS TEXT);
  INSERT INTO sync_dirty (tbl, local_key, op) VALUES ('attachments', CAST(NEW."id" AS TEXT), 'upsert');
END;
CREATE TRIGGER sync_attachments_del AFTER DELETE ON attachments WHEN (SELECT applying FROM sync_flag) = 0
BEGIN
  DELETE FROM sync_dirty WHERE tbl = 'attachments' AND local_key = CAST(OLD."id" AS TEXT);
  INSERT INTO sync_dirty (tbl, local_key, op) VALUES ('attachments', CAST(OLD."id" AS TEXT), 'delete');
END;
CREATE TRIGGER sync_strategies_ins AFTER INSERT ON strategies WHEN (SELECT applying FROM sync_flag) = 0
BEGIN
  INSERT INTO sync_map (tbl, local_key, uid) SELECT 'strategies', CAST(NEW."id" AS TEXT), lower(hex(randomblob(4)) || '-' || hex(randomblob(2)) || '-4' || substr(hex(randomblob(2)), 2) || '-' || substr('89ab', abs(random()) % 4 + 1, 1) || substr(hex(randomblob(2)), 2) || '-' || hex(randomblob(6)))
    WHERE NOT EXISTS (SELECT 1 FROM sync_map WHERE tbl = 'strategies' AND local_key = CAST(NEW."id" AS TEXT));
  DELETE FROM sync_dirty WHERE tbl = 'strategies' AND local_key = CAST(NEW."id" AS TEXT);
  INSERT INTO sync_dirty (tbl, local_key, op) VALUES ('strategies', CAST(NEW."id" AS TEXT), 'upsert');
END;
CREATE TRIGGER sync_strategies_upd AFTER UPDATE ON strategies WHEN (SELECT applying FROM sync_flag) = 0
BEGIN
  INSERT INTO sync_map (tbl, local_key, uid) SELECT 'strategies', CAST(NEW."id" AS TEXT), lower(hex(randomblob(4)) || '-' || hex(randomblob(2)) || '-4' || substr(hex(randomblob(2)), 2) || '-' || substr('89ab', abs(random()) % 4 + 1, 1) || substr(hex(randomblob(2)), 2) || '-' || hex(randomblob(6)))
    WHERE NOT EXISTS (SELECT 1 FROM sync_map WHERE tbl = 'strategies' AND local_key = CAST(NEW."id" AS TEXT));
  DELETE FROM sync_dirty WHERE tbl = 'strategies' AND local_key = CAST(NEW."id" AS TEXT);
  INSERT INTO sync_dirty (tbl, local_key, op) VALUES ('strategies', CAST(NEW."id" AS TEXT), 'upsert');
END;
CREATE TRIGGER sync_strategies_del AFTER DELETE ON strategies WHEN (SELECT applying FROM sync_flag) = 0
BEGIN
  DELETE FROM sync_dirty WHERE tbl = 'strategies' AND local_key = CAST(OLD."id" AS TEXT);
  INSERT INTO sync_dirty (tbl, local_key, op) VALUES ('strategies', CAST(OLD."id" AS TEXT), 'delete');
END;
CREATE TRIGGER sync_assistant_projects_ins AFTER INSERT ON assistant_projects WHEN (SELECT applying FROM sync_flag) = 0
BEGIN
  INSERT INTO sync_map (tbl, local_key, uid) SELECT 'assistant_projects', CAST(NEW."id" AS TEXT), lower(hex(randomblob(4)) || '-' || hex(randomblob(2)) || '-4' || substr(hex(randomblob(2)), 2) || '-' || substr('89ab', abs(random()) % 4 + 1, 1) || substr(hex(randomblob(2)), 2) || '-' || hex(randomblob(6)))
    WHERE NOT EXISTS (SELECT 1 FROM sync_map WHERE tbl = 'assistant_projects' AND local_key = CAST(NEW."id" AS TEXT));
  DELETE FROM sync_dirty WHERE tbl = 'assistant_projects' AND local_key = CAST(NEW."id" AS TEXT);
  INSERT INTO sync_dirty (tbl, local_key, op) VALUES ('assistant_projects', CAST(NEW."id" AS TEXT), 'upsert');
END;
CREATE TRIGGER sync_assistant_projects_upd AFTER UPDATE ON assistant_projects WHEN (SELECT applying FROM sync_flag) = 0
BEGIN
  INSERT INTO sync_map (tbl, local_key, uid) SELECT 'assistant_projects', CAST(NEW."id" AS TEXT), lower(hex(randomblob(4)) || '-' || hex(randomblob(2)) || '-4' || substr(hex(randomblob(2)), 2) || '-' || substr('89ab', abs(random()) % 4 + 1, 1) || substr(hex(randomblob(2)), 2) || '-' || hex(randomblob(6)))
    WHERE NOT EXISTS (SELECT 1 FROM sync_map WHERE tbl = 'assistant_projects' AND local_key = CAST(NEW."id" AS TEXT));
  DELETE FROM sync_dirty WHERE tbl = 'assistant_projects' AND local_key = CAST(NEW."id" AS TEXT);
  INSERT INTO sync_dirty (tbl, local_key, op) VALUES ('assistant_projects', CAST(NEW."id" AS TEXT), 'upsert');
END;
CREATE TRIGGER sync_assistant_projects_del AFTER DELETE ON assistant_projects WHEN (SELECT applying FROM sync_flag) = 0
BEGIN
  DELETE FROM sync_dirty WHERE tbl = 'assistant_projects' AND local_key = CAST(OLD."id" AS TEXT);
  INSERT INTO sync_dirty (tbl, local_key, op) VALUES ('assistant_projects', CAST(OLD."id" AS TEXT), 'delete');
END;
CREATE TRIGGER sync_assistant_project_files_ins AFTER INSERT ON assistant_project_files WHEN (SELECT applying FROM sync_flag) = 0
BEGIN
  INSERT INTO sync_map (tbl, local_key, uid) SELECT 'assistant_project_files', CAST(NEW."project_id" AS TEXT) || ':' || CAST(NEW."attachment_id" AS TEXT), NULL
    WHERE NOT EXISTS (SELECT 1 FROM sync_map WHERE tbl = 'assistant_project_files' AND local_key = CAST(NEW."project_id" AS TEXT) || ':' || CAST(NEW."attachment_id" AS TEXT));
  DELETE FROM sync_dirty WHERE tbl = 'assistant_project_files' AND local_key = CAST(NEW."project_id" AS TEXT) || ':' || CAST(NEW."attachment_id" AS TEXT);
  INSERT INTO sync_dirty (tbl, local_key, op) VALUES ('assistant_project_files', CAST(NEW."project_id" AS TEXT) || ':' || CAST(NEW."attachment_id" AS TEXT), 'upsert');
END;
CREATE TRIGGER sync_assistant_project_files_upd AFTER UPDATE ON assistant_project_files WHEN (SELECT applying FROM sync_flag) = 0
BEGIN
  DELETE FROM sync_dirty WHERE tbl = 'assistant_project_files' AND local_key = CAST(OLD."project_id" AS TEXT) || ':' || CAST(OLD."attachment_id" AS TEXT) AND CAST(OLD."project_id" AS TEXT) || ':' || CAST(OLD."attachment_id" AS TEXT) <> CAST(NEW."project_id" AS TEXT) || ':' || CAST(NEW."attachment_id" AS TEXT);
  INSERT INTO sync_dirty (tbl, local_key, op) SELECT 'assistant_project_files', CAST(OLD."project_id" AS TEXT) || ':' || CAST(OLD."attachment_id" AS TEXT), 'delete' WHERE CAST(OLD."project_id" AS TEXT) || ':' || CAST(OLD."attachment_id" AS TEXT) <> CAST(NEW."project_id" AS TEXT) || ':' || CAST(NEW."attachment_id" AS TEXT);
  INSERT INTO sync_map (tbl, local_key, uid) SELECT 'assistant_project_files', CAST(NEW."project_id" AS TEXT) || ':' || CAST(NEW."attachment_id" AS TEXT), NULL
    WHERE NOT EXISTS (SELECT 1 FROM sync_map WHERE tbl = 'assistant_project_files' AND local_key = CAST(NEW."project_id" AS TEXT) || ':' || CAST(NEW."attachment_id" AS TEXT));
  DELETE FROM sync_dirty WHERE tbl = 'assistant_project_files' AND local_key = CAST(NEW."project_id" AS TEXT) || ':' || CAST(NEW."attachment_id" AS TEXT);
  INSERT INTO sync_dirty (tbl, local_key, op) VALUES ('assistant_project_files', CAST(NEW."project_id" AS TEXT) || ':' || CAST(NEW."attachment_id" AS TEXT), 'upsert');
END;
CREATE TRIGGER sync_assistant_project_files_del AFTER DELETE ON assistant_project_files WHEN (SELECT applying FROM sync_flag) = 0
BEGIN
  DELETE FROM sync_dirty WHERE tbl = 'assistant_project_files' AND local_key = CAST(OLD."project_id" AS TEXT) || ':' || CAST(OLD."attachment_id" AS TEXT);
  INSERT INTO sync_dirty (tbl, local_key, op) VALUES ('assistant_project_files', CAST(OLD."project_id" AS TEXT) || ':' || CAST(OLD."attachment_id" AS TEXT), 'delete');
END;
CREATE TRIGGER sync_plans_ins AFTER INSERT ON plans WHEN (SELECT applying FROM sync_flag) = 0
BEGIN
  INSERT INTO sync_map (tbl, local_key, uid) SELECT 'plans', CAST(NEW."id" AS TEXT), lower(hex(randomblob(4)) || '-' || hex(randomblob(2)) || '-4' || substr(hex(randomblob(2)), 2) || '-' || substr('89ab', abs(random()) % 4 + 1, 1) || substr(hex(randomblob(2)), 2) || '-' || hex(randomblob(6)))
    WHERE NOT EXISTS (SELECT 1 FROM sync_map WHERE tbl = 'plans' AND local_key = CAST(NEW."id" AS TEXT));
  DELETE FROM sync_dirty WHERE tbl = 'plans' AND local_key = CAST(NEW."id" AS TEXT);
  INSERT INTO sync_dirty (tbl, local_key, op) VALUES ('plans', CAST(NEW."id" AS TEXT), 'upsert');
END;
CREATE TRIGGER sync_plans_upd AFTER UPDATE ON plans WHEN (SELECT applying FROM sync_flag) = 0
BEGIN
  INSERT INTO sync_map (tbl, local_key, uid) SELECT 'plans', CAST(NEW."id" AS TEXT), lower(hex(randomblob(4)) || '-' || hex(randomblob(2)) || '-4' || substr(hex(randomblob(2)), 2) || '-' || substr('89ab', abs(random()) % 4 + 1, 1) || substr(hex(randomblob(2)), 2) || '-' || hex(randomblob(6)))
    WHERE NOT EXISTS (SELECT 1 FROM sync_map WHERE tbl = 'plans' AND local_key = CAST(NEW."id" AS TEXT));
  DELETE FROM sync_dirty WHERE tbl = 'plans' AND local_key = CAST(NEW."id" AS TEXT);
  INSERT INTO sync_dirty (tbl, local_key, op) VALUES ('plans', CAST(NEW."id" AS TEXT), 'upsert');
END;
CREATE TRIGGER sync_plans_del AFTER DELETE ON plans WHEN (SELECT applying FROM sync_flag) = 0
BEGIN
  DELETE FROM sync_dirty WHERE tbl = 'plans' AND local_key = CAST(OLD."id" AS TEXT);
  INSERT INTO sync_dirty (tbl, local_key, op) VALUES ('plans', CAST(OLD."id" AS TEXT), 'delete');
END;
CREATE TRIGGER sync_plan_steps_ins AFTER INSERT ON plan_steps WHEN (SELECT applying FROM sync_flag) = 0
BEGIN
  INSERT INTO sync_map (tbl, local_key, uid) SELECT 'plan_steps', CAST(NEW."id" AS TEXT), lower(hex(randomblob(4)) || '-' || hex(randomblob(2)) || '-4' || substr(hex(randomblob(2)), 2) || '-' || substr('89ab', abs(random()) % 4 + 1, 1) || substr(hex(randomblob(2)), 2) || '-' || hex(randomblob(6)))
    WHERE NOT EXISTS (SELECT 1 FROM sync_map WHERE tbl = 'plan_steps' AND local_key = CAST(NEW."id" AS TEXT));
  DELETE FROM sync_dirty WHERE tbl = 'plan_steps' AND local_key = CAST(NEW."id" AS TEXT);
  INSERT INTO sync_dirty (tbl, local_key, op) VALUES ('plan_steps', CAST(NEW."id" AS TEXT), 'upsert');
END;
CREATE TRIGGER sync_plan_steps_upd AFTER UPDATE ON plan_steps WHEN (SELECT applying FROM sync_flag) = 0
BEGIN
  INSERT INTO sync_map (tbl, local_key, uid) SELECT 'plan_steps', CAST(NEW."id" AS TEXT), lower(hex(randomblob(4)) || '-' || hex(randomblob(2)) || '-4' || substr(hex(randomblob(2)), 2) || '-' || substr('89ab', abs(random()) % 4 + 1, 1) || substr(hex(randomblob(2)), 2) || '-' || hex(randomblob(6)))
    WHERE NOT EXISTS (SELECT 1 FROM sync_map WHERE tbl = 'plan_steps' AND local_key = CAST(NEW."id" AS TEXT));
  DELETE FROM sync_dirty WHERE tbl = 'plan_steps' AND local_key = CAST(NEW."id" AS TEXT);
  INSERT INTO sync_dirty (tbl, local_key, op) VALUES ('plan_steps', CAST(NEW."id" AS TEXT), 'upsert');
END;
CREATE TRIGGER sync_plan_steps_del AFTER DELETE ON plan_steps WHEN (SELECT applying FROM sync_flag) = 0
BEGIN
  DELETE FROM sync_dirty WHERE tbl = 'plan_steps' AND local_key = CAST(OLD."id" AS TEXT);
  INSERT INTO sync_dirty (tbl, local_key, op) VALUES ('plan_steps', CAST(OLD."id" AS TEXT), 'delete');
END;
CREATE TRIGGER sync_settings_ins AFTER INSERT ON settings WHEN (SELECT applying FROM sync_flag) = 0
BEGIN
  INSERT INTO sync_map (tbl, local_key, uid) SELECT 'settings', CAST(NEW."key" AS TEXT), NULL
    WHERE NOT EXISTS (SELECT 1 FROM sync_map WHERE tbl = 'settings' AND local_key = CAST(NEW."key" AS TEXT));
  DELETE FROM sync_dirty WHERE tbl = 'settings' AND local_key = CAST(NEW."key" AS TEXT);
  INSERT INTO sync_dirty (tbl, local_key, op) VALUES ('settings', CAST(NEW."key" AS TEXT), 'upsert');
END;
CREATE TRIGGER sync_settings_upd AFTER UPDATE ON settings WHEN (SELECT applying FROM sync_flag) = 0
BEGIN
  DELETE FROM sync_dirty WHERE tbl = 'settings' AND local_key = CAST(OLD."key" AS TEXT) AND CAST(OLD."key" AS TEXT) <> CAST(NEW."key" AS TEXT);
  INSERT INTO sync_dirty (tbl, local_key, op) SELECT 'settings', CAST(OLD."key" AS TEXT), 'delete' WHERE CAST(OLD."key" AS TEXT) <> CAST(NEW."key" AS TEXT);
  INSERT INTO sync_map (tbl, local_key, uid) SELECT 'settings', CAST(NEW."key" AS TEXT), NULL
    WHERE NOT EXISTS (SELECT 1 FROM sync_map WHERE tbl = 'settings' AND local_key = CAST(NEW."key" AS TEXT));
  DELETE FROM sync_dirty WHERE tbl = 'settings' AND local_key = CAST(NEW."key" AS TEXT);
  INSERT INTO sync_dirty (tbl, local_key, op) VALUES ('settings', CAST(NEW."key" AS TEXT), 'upsert');
END;
CREATE TRIGGER sync_settings_del AFTER DELETE ON settings WHEN (SELECT applying FROM sync_flag) = 0
BEGIN
  DELETE FROM sync_dirty WHERE tbl = 'settings' AND local_key = CAST(OLD."key" AS TEXT);
  INSERT INTO sync_dirty (tbl, local_key, op) VALUES ('settings', CAST(OLD."key" AS TEXT), 'delete');
END;
INSERT OR IGNORE INTO sync_map (tbl, local_key, uid) SELECT 'buckets', CAST(buckets."id" AS TEXT), lower(hex(randomblob(4)) || '-' || hex(randomblob(2)) || '-4' || substr(hex(randomblob(2)), 2) || '-' || substr('89ab', abs(random()) % 4 + 1, 1) || substr(hex(randomblob(2)), 2) || '-' || hex(randomblob(6))) FROM buckets;
INSERT INTO sync_dirty (tbl, local_key, op) SELECT 'buckets', CAST(buckets."id" AS TEXT), 'upsert' FROM buckets WHERE true
  ON CONFLICT (tbl, local_key) DO UPDATE SET op = 'upsert';
INSERT OR IGNORE INTO sync_map (tbl, local_key, uid) SELECT 'events', CAST(events."id" AS TEXT), lower(hex(randomblob(4)) || '-' || hex(randomblob(2)) || '-4' || substr(hex(randomblob(2)), 2) || '-' || substr('89ab', abs(random()) % 4 + 1, 1) || substr(hex(randomblob(2)), 2) || '-' || hex(randomblob(6))) FROM events;
INSERT INTO sync_dirty (tbl, local_key, op) SELECT 'events', CAST(events."id" AS TEXT), 'upsert' FROM events WHERE true
  ON CONFLICT (tbl, local_key) DO UPDATE SET op = 'upsert';
INSERT OR IGNORE INTO sync_map (tbl, local_key, uid) SELECT 'tasks', CAST(tasks."id" AS TEXT), lower(hex(randomblob(4)) || '-' || hex(randomblob(2)) || '-4' || substr(hex(randomblob(2)), 2) || '-' || substr('89ab', abs(random()) % 4 + 1, 1) || substr(hex(randomblob(2)), 2) || '-' || hex(randomblob(6))) FROM tasks;
INSERT INTO sync_dirty (tbl, local_key, op) SELECT 'tasks', CAST(tasks."id" AS TEXT), 'upsert' FROM tasks WHERE true
  ON CONFLICT (tbl, local_key) DO UPDATE SET op = 'upsert';
INSERT OR IGNORE INTO sync_map (tbl, local_key, uid) SELECT 'subtasks', CAST(subtasks."id" AS TEXT), lower(hex(randomblob(4)) || '-' || hex(randomblob(2)) || '-4' || substr(hex(randomblob(2)), 2) || '-' || substr('89ab', abs(random()) % 4 + 1, 1) || substr(hex(randomblob(2)), 2) || '-' || hex(randomblob(6))) FROM subtasks;
INSERT INTO sync_dirty (tbl, local_key, op) SELECT 'subtasks', CAST(subtasks."id" AS TEXT), 'upsert' FROM subtasks WHERE true
  ON CONFLICT (tbl, local_key) DO UPDATE SET op = 'upsert';
INSERT OR IGNORE INTO sync_map (tbl, local_key, uid) SELECT 'notes', CAST(notes."id" AS TEXT), lower(hex(randomblob(4)) || '-' || hex(randomblob(2)) || '-4' || substr(hex(randomblob(2)), 2) || '-' || substr('89ab', abs(random()) % 4 + 1, 1) || substr(hex(randomblob(2)), 2) || '-' || hex(randomblob(6))) FROM notes;
INSERT INTO sync_dirty (tbl, local_key, op) SELECT 'notes', CAST(notes."id" AS TEXT), 'upsert' FROM notes WHERE true
  ON CONFLICT (tbl, local_key) DO UPDATE SET op = 'upsert';
INSERT OR IGNORE INTO sync_map (tbl, local_key, uid) SELECT 'doc_pages', CAST(doc_pages."id" AS TEXT), lower(hex(randomblob(4)) || '-' || hex(randomblob(2)) || '-4' || substr(hex(randomblob(2)), 2) || '-' || substr('89ab', abs(random()) % 4 + 1, 1) || substr(hex(randomblob(2)), 2) || '-' || hex(randomblob(6))) FROM doc_pages;
INSERT INTO sync_dirty (tbl, local_key, op) SELECT 'doc_pages', CAST(doc_pages."id" AS TEXT), 'upsert' FROM doc_pages WHERE true
  ON CONFLICT (tbl, local_key) DO UPDATE SET op = 'upsert';
INSERT OR IGNORE INTO sync_map (tbl, local_key, uid) SELECT 'doc_images', CAST(doc_images."id" AS TEXT), lower(hex(randomblob(4)) || '-' || hex(randomblob(2)) || '-4' || substr(hex(randomblob(2)), 2) || '-' || substr('89ab', abs(random()) % 4 + 1, 1) || substr(hex(randomblob(2)), 2) || '-' || hex(randomblob(6))) FROM doc_images;
INSERT INTO sync_dirty (tbl, local_key, op) SELECT 'doc_images', CAST(doc_images."id" AS TEXT), 'upsert' FROM doc_images WHERE true
  ON CONFLICT (tbl, local_key) DO UPDATE SET op = 'upsert';
INSERT OR IGNORE INTO sync_map (tbl, local_key, uid) SELECT 'attachments', CAST(attachments."id" AS TEXT), lower(hex(randomblob(4)) || '-' || hex(randomblob(2)) || '-4' || substr(hex(randomblob(2)), 2) || '-' || substr('89ab', abs(random()) % 4 + 1, 1) || substr(hex(randomblob(2)), 2) || '-' || hex(randomblob(6))) FROM attachments;
INSERT INTO sync_dirty (tbl, local_key, op) SELECT 'attachments', CAST(attachments."id" AS TEXT), 'upsert' FROM attachments WHERE true
  ON CONFLICT (tbl, local_key) DO UPDATE SET op = 'upsert';
INSERT OR IGNORE INTO sync_map (tbl, local_key, uid) SELECT 'strategies', CAST(strategies."id" AS TEXT), lower(hex(randomblob(4)) || '-' || hex(randomblob(2)) || '-4' || substr(hex(randomblob(2)), 2) || '-' || substr('89ab', abs(random()) % 4 + 1, 1) || substr(hex(randomblob(2)), 2) || '-' || hex(randomblob(6))) FROM strategies;
INSERT INTO sync_dirty (tbl, local_key, op) SELECT 'strategies', CAST(strategies."id" AS TEXT), 'upsert' FROM strategies WHERE true
  ON CONFLICT (tbl, local_key) DO UPDATE SET op = 'upsert';
INSERT OR IGNORE INTO sync_map (tbl, local_key, uid) SELECT 'assistant_projects', CAST(assistant_projects."id" AS TEXT), lower(hex(randomblob(4)) || '-' || hex(randomblob(2)) || '-4' || substr(hex(randomblob(2)), 2) || '-' || substr('89ab', abs(random()) % 4 + 1, 1) || substr(hex(randomblob(2)), 2) || '-' || hex(randomblob(6))) FROM assistant_projects;
INSERT INTO sync_dirty (tbl, local_key, op) SELECT 'assistant_projects', CAST(assistant_projects."id" AS TEXT), 'upsert' FROM assistant_projects WHERE true
  ON CONFLICT (tbl, local_key) DO UPDATE SET op = 'upsert';
INSERT OR IGNORE INTO sync_map (tbl, local_key, uid) SELECT 'assistant_project_files', CAST(assistant_project_files."project_id" AS TEXT) || ':' || CAST(assistant_project_files."attachment_id" AS TEXT), NULL FROM assistant_project_files;
INSERT INTO sync_dirty (tbl, local_key, op) SELECT 'assistant_project_files', CAST(assistant_project_files."project_id" AS TEXT) || ':' || CAST(assistant_project_files."attachment_id" AS TEXT), 'upsert' FROM assistant_project_files WHERE true
  ON CONFLICT (tbl, local_key) DO UPDATE SET op = 'upsert';
INSERT OR IGNORE INTO sync_map (tbl, local_key, uid) SELECT 'plans', CAST(plans."id" AS TEXT), lower(hex(randomblob(4)) || '-' || hex(randomblob(2)) || '-4' || substr(hex(randomblob(2)), 2) || '-' || substr('89ab', abs(random()) % 4 + 1, 1) || substr(hex(randomblob(2)), 2) || '-' || hex(randomblob(6))) FROM plans;
INSERT INTO sync_dirty (tbl, local_key, op) SELECT 'plans', CAST(plans."id" AS TEXT), 'upsert' FROM plans WHERE true
  ON CONFLICT (tbl, local_key) DO UPDATE SET op = 'upsert';
INSERT OR IGNORE INTO sync_map (tbl, local_key, uid) SELECT 'plan_steps', CAST(plan_steps."id" AS TEXT), lower(hex(randomblob(4)) || '-' || hex(randomblob(2)) || '-4' || substr(hex(randomblob(2)), 2) || '-' || substr('89ab', abs(random()) % 4 + 1, 1) || substr(hex(randomblob(2)), 2) || '-' || hex(randomblob(6))) FROM plan_steps;
INSERT INTO sync_dirty (tbl, local_key, op) SELECT 'plan_steps', CAST(plan_steps."id" AS TEXT), 'upsert' FROM plan_steps WHERE true
  ON CONFLICT (tbl, local_key) DO UPDATE SET op = 'upsert';
INSERT OR IGNORE INTO sync_map (tbl, local_key, uid) SELECT 'settings', CAST(settings."key" AS TEXT), NULL FROM settings;
INSERT INTO sync_dirty (tbl, local_key, op) SELECT 'settings', CAST(settings."key" AS TEXT), 'upsert' FROM settings WHERE true
  ON CONFLICT (tbl, local_key) DO UPDATE SET op = 'upsert';
