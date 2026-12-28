-- Wissenszentrum: die Tabellen der App in Supabase.
--
-- Sie entsprechen den Tabellen der lokalen SQLite-Datei (`src-tauri/src/db.rs`), mit diesen Unterschieden:
--   - `id` ist eine UUID (lokal eine fortlaufende Zahl). Die App führt beide: die Zahl lokal, die UUID für den Abgleich.
--     Verweise zwischen Zeilen sind hier UUIDs.
--   - Wahrheitswerte sind `boolean` (lokal 0 und 1). Zeiten bleiben `text` im Format `YYYY-MM-DD HH:MM:SS`, wie lokal:
--     Termine haben keine Zeitzone.
--   - Jede Zeile gehört einem Nutzer (`user_id`); Schlüssel und Verweise führen `user_id` mit und können so nie auf
--     Zeilen eines anderen Nutzers zeigen.
--   - Verwaltungsspalten für den Abgleich (siehe `…_sync_core.sql`).
--   - Nicht dabei: `local_only` (solche Zeilen verlassen den Rechner nie), die alten Tabellen `strategy_nodes` und
--     `strategy_edges`, die Chats des Assistenten und `doc_images.data` bzw. `attachments.data`. Die Bytes liegen im
--     Storage (`…_storage.sql`) unter `<user_id>/<sha256>`; hier stehen Prüfsumme und Größe.
--   - `diagrams` heißt lokal noch `strategies`.
--
-- Fremdschlüssel sind sofort wirksam, ohne Weitergabe von Löschungen: Gelöscht wird per Löschmarke (`deleted_at`). Die App
-- schickt Eltern vor Kindern. Eine Zeile mit unbekanntem Verweis lehnt `sync_push` einzeln ab (Status `error`).

-- Bei neuen Tabellen: diesen Block (Verwaltungsspalten) und den Eintrag in `sync_tables()` nicht vergessen.
-- user_id         uuid        not null default auth.uid() references auth.users (id) on delete cascade,
-- sync_rev        bigint      not null default 1,
-- sync_seq        bigint      not null default 0,
-- sync_device     text        not null default '',
-- sync_at         timestamptz not null default now(),
-- deleted_at      timestamptz,

-- --- Aufgaben ----------------------------------------------------------------------------------------------------------

create table public.buckets (
  user_id         uuid        not null default auth.uid() references auth.users (id) on delete cascade,
  id              uuid        not null default gen_random_uuid(),
  name            text        not null,
  position        integer     not null default 0,
  created_at      text        not null default to_char(now() at time zone 'utc', 'YYYY-MM-DD HH24:MI:SS'),
  -- Beim Erledigen einer Aufgabe in diesen Bucket verschieben
  on_complete_bucket_id uuid,
  color           text        not null default '',
  sync_rev        bigint      not null default 1,
  sync_seq        bigint      not null default 0,
  sync_device     text        not null default '',
  sync_at         timestamptz not null default now(),
  deleted_at      timestamptz,
  primary key (user_id, id),
  foreign key (user_id, on_complete_bucket_id) references public.buckets (user_id, id)
);

create table public.events (
  user_id         uuid        not null default auth.uid() references auth.users (id) on delete cascade,
  id              uuid        not null default gen_random_uuid(),
  title           text        not null,
  description     text        not null default '',
  location        text        not null default '',
  starts_at       text        not null,
  ends_at         text        not null,
  all_day         boolean     not null default false,
  created_at      text        not null default to_char(now() at time zone 'utc', 'YYYY-MM-DD HH24:MI:SS'),
  updated_at      text        not null default to_char(now() at time zone 'utc', 'YYYY-MM-DD HH24:MI:SS'),
  sync_rev        bigint      not null default 1,
  sync_seq        bigint      not null default 0,
  sync_device     text        not null default '',
  sync_at         timestamptz not null default now(),
  deleted_at      timestamptz,
  primary key (user_id, id),
  check (ends_at >= starts_at)
);

create table public.tasks (
  user_id          uuid        not null default auth.uid() references auth.users (id) on delete cascade,
  id               uuid        not null default gen_random_uuid(),
  bucket_id        uuid,
  title            text        not null,
  description      text        not null default '',
  priority         text        not null default 'medium' check (priority in ('high', 'medium', 'low')),
  due_date         text,
  done             boolean     not null default false,
  position         integer     not null default 0,
  created_at       text        not null default to_char(now() at time zone 'utc', 'YYYY-MM-DD HH24:MI:SS'),
  updated_at       text        not null default to_char(now() at time zone 'utc', 'YYYY-MM-DD HH24:MI:SS'),
  completed_at     text,
  show_subtasks    boolean     not null default false,
  start_date       text,
  show_description boolean     not null default false,
  -- An einen Termin gehängt: Abstand in Tagen (negativ = davor)
  event_id         uuid,
  event_offset     integer,
  sync_rev         bigint      not null default 1,
  sync_seq         bigint      not null default 0,
  sync_device      text        not null default '',
  sync_at          timestamptz not null default now(),
  deleted_at       timestamptz,
  primary key (user_id, id),
  foreign key (user_id, bucket_id) references public.buckets (user_id, id),
  foreign key (user_id, event_id)  references public.events  (user_id, id)
);

create table public.subtasks (
  user_id         uuid        not null default auth.uid() references auth.users (id) on delete cascade,
  id              uuid        not null default gen_random_uuid(),
  task_id         uuid        not null,
  title           text        not null,
  done            boolean     not null default false,
  position        integer     not null default 0,
  sync_rev        bigint      not null default 1,
  sync_seq        bigint      not null default 0,
  sync_device     text        not null default '',
  sync_at         timestamptz not null default now(),
  deleted_at      timestamptz,
  primary key (user_id, id),
  foreign key (user_id, task_id) references public.tasks (user_id, id)
);

-- --- Notizen und Dokumentation -----------------------------------------------------------------------------------------

create table public.notes (
  user_id         uuid        not null default auth.uid() references auth.users (id) on delete cascade,
  id              uuid        not null default gen_random_uuid(),
  title           text        not null default '',
  -- HTML (TipTap). Bilder und Anhänge stehen als `data-image-id` bzw. `data-file-id` darin: hier mit der UUID, lokal mit der Zahl.
  content         text        not null default '',
  plain           text        not null default '',
  folder          text        not null default '',
  pinned          boolean     not null default false,
  created_at      text        not null default to_char(now() at time zone 'utc', 'YYYY-MM-DD HH24:MI:SS'),
  updated_at      text        not null default to_char(now() at time zone 'utc', 'YYYY-MM-DD HH24:MI:SS'),
  sync_rev        bigint      not null default 1,
  sync_seq        bigint      not null default 0,
  sync_device     text        not null default '',
  sync_at         timestamptz not null default now(),
  deleted_at      timestamptz,
  primary key (user_id, id)
);

create table public.doc_pages (
  user_id         uuid        not null default auth.uid() references auth.users (id) on delete cascade,
  id              uuid        not null default gen_random_uuid(),
  parent_id       uuid,
  title           text        not null default '',
  content         text        not null default '',
  plain           text        not null default '',
  position        integer     not null default 0,
  favorite        boolean     not null default false,
  created_at      text        not null default to_char(now() at time zone 'utc', 'YYYY-MM-DD HH24:MI:SS'),
  updated_at      text        not null default to_char(now() at time zone 'utc', 'YYYY-MM-DD HH24:MI:SS'),
  kind            text        not null default 'page'   check (kind in ('page', 'folder')),
  layout          text        not null default 'normal' check (layout in ('normal', 'wide')),
  sync_rev        bigint      not null default 1,
  sync_seq        bigint      not null default 0,
  sync_device     text        not null default '',
  sync_at         timestamptz not null default now(),
  deleted_at      timestamptz,
  primary key (user_id, id),
  foreign key (user_id, parent_id) references public.doc_pages (user_id, id)
);

-- Bilder in Seiten. Die Bytes liegen im Storage: `<user_id>/<sha256>`
create table public.doc_images (
  user_id         uuid        not null default auth.uid() references auth.users (id) on delete cascade,
  id              uuid        not null default gen_random_uuid(),
  mime            text        not null,
  sha256          text        not null check (sha256 ~ '^[0-9a-f]{64}$'),
  size            integer     not null check (size >= 0),
  created_at      text        not null default to_char(now() at time zone 'utc', 'YYYY-MM-DD HH24:MI:SS'),
  sync_rev        bigint      not null default 1,
  sync_seq        bigint      not null default 0,
  sync_device     text        not null default '',
  sync_at         timestamptz not null default now(),
  deleted_at      timestamptz,
  primary key (user_id, id)
);

-- Dateianhänge in Notizen und Dokumentation. Die Bytes liegen im Storage: `<user_id>/<sha256>`
create table public.attachments (
  user_id         uuid        not null default auth.uid() references auth.users (id) on delete cascade,
  id              uuid        not null default gen_random_uuid(),
  name            text        not null,
  mime            text        not null default 'application/octet-stream',
  size            integer     not null check (size >= 0),
  sha256          text        not null check (sha256 ~ '^[0-9a-f]{64}$'),
  created_at      text        not null default to_char(now() at time zone 'utc', 'YYYY-MM-DD HH24:MI:SS'),
  sync_rev        bigint      not null default 1,
  sync_seq        bigint      not null default 0,
  sync_device     text        not null default '',
  sync_at         timestamptz not null default now(),
  deleted_at      timestamptz,
  primary key (user_id, id)
);

-- --- Diagramme ---------------------------------------------------------------------------------------------------------

-- Lokal `strategies`. Ein Diagramm ist ein Dokument: `doc` ist sein JSON als Text, so wie die App es speichert
-- (Elemente und Verbindungen; Verweise auf Seiten stehen darin als `nodes[].link.id`, hier mit der UUID).
create table public.diagrams (
  user_id         uuid        not null default auth.uid() references auth.users (id) on delete cascade,
  id              uuid        not null default gen_random_uuid(),
  title           text        not null,
  updated_at      text        not null default to_char(now() at time zone 'utc', 'YYYY-MM-DD HH24:MI:SS'),
  doc             text        not null default '',
  sync_rev        bigint      not null default 1,
  sync_seq        bigint      not null default 0,
  sync_device     text        not null default '',
  sync_at         timestamptz not null default now(),
  deleted_at      timestamptz,
  primary key (user_id, id)
);

-- --- Assistent: Projekte und Pläne -------------------------------------------------------------------------------------

create table public.assistant_projects (
  user_id         uuid        not null default auth.uid() references auth.users (id) on delete cascade,
  id              uuid        not null default gen_random_uuid(),
  name            text        not null,
  doc_id          uuid,
  instructions    text        not null default '',
  position        integer     not null default 0,
  created_at      text        not null default to_char(now() at time zone 'utc', 'YYYY-MM-DD HH24:MI:SS'),
  sync_rev        bigint      not null default 1,
  sync_seq        bigint      not null default 0,
  sync_device     text        not null default '',
  sync_at         timestamptz not null default now(),
  deleted_at      timestamptz,
  primary key (user_id, id),
  foreign key (user_id, doc_id) references public.doc_pages (user_id, id)
);

-- Lokal ohne eigene ID (Schlüssel: Projekt und Anhang). Die App bildet die `id` fest aus beiden (UUID v5), damit zwei
-- Rechner, die dieselbe Datei hinzufügen, dieselbe Zeile meinen.
create table public.assistant_project_files (
  user_id         uuid        not null default auth.uid() references auth.users (id) on delete cascade,
  id              uuid        not null,
  project_id      uuid        not null,
  attachment_id   uuid        not null,
  position        integer     not null default 0,
  added_at        text        not null default to_char(now() at time zone 'utc', 'YYYY-MM-DD HH24:MI:SS'),
  sync_rev        bigint      not null default 1,
  sync_seq        bigint      not null default 0,
  sync_device     text        not null default '',
  sync_at         timestamptz not null default now(),
  deleted_at      timestamptz,
  primary key (user_id, id),
  unique (user_id, project_id, attachment_id),
  foreign key (user_id, project_id)    references public.assistant_projects (user_id, id),
  foreign key (user_id, attachment_id) references public.attachments (user_id, id)
);

create table public.plans (
  user_id         uuid        not null default auth.uid() references auth.users (id) on delete cascade,
  id              uuid        not null default gen_random_uuid(),
  project_id      uuid        not null,
  title           text        not null,
  goal            text        not null default '',
  status          text        not null default 'draft' check (status in ('draft', 'active', 'done')),
  created_at      text        not null default to_char(now() at time zone 'utc', 'YYYY-MM-DD HH24:MI:SS'),
  updated_at      text        not null default to_char(now() at time zone 'utc', 'YYYY-MM-DD HH24:MI:SS'),
  sync_rev        bigint      not null default 1,
  sync_seq        bigint      not null default 0,
  sync_device     text        not null default '',
  sync_at         timestamptz not null default now(),
  deleted_at      timestamptz,
  primary key (user_id, id),
  foreign key (user_id, project_id) references public.assistant_projects (user_id, id)
);

create table public.plan_steps (
  user_id         uuid        not null default auth.uid() references auth.users (id) on delete cascade,
  id              uuid        not null default gen_random_uuid(),
  plan_id         uuid        not null,
  position        integer     not null default 0,
  title           text        not null,
  detail          text        not null default '',
  criterion       text        not null default '',
  status          text        not null default 'open' check (status in ('open', 'active', 'done', 'skipped')),
  result          text        not null default '',
  completed_at    text,
  sync_rev        bigint      not null default 1,
  sync_seq        bigint      not null default 0,
  sync_device     text        not null default '',
  sync_at         timestamptz not null default now(),
  deleted_at      timestamptz,
  primary key (user_id, id),
  foreign key (user_id, plan_id) references public.plans (user_id, id)
);

-- --- Einstellungen -----------------------------------------------------------------------------------------------------

-- Nur Einstellungen, die für alle Rechner gelten (zum Beispiel Name im Profil). Rechnerbezogenes (Pfade) bleibt lokal.
-- Die `id` bildet die App fest aus dem Schlüssel (UUID v5).
create table public.settings (
  user_id         uuid        not null default auth.uid() references auth.users (id) on delete cascade,
  id              uuid        not null,
  key             text        not null,
  value           text        not null,
  sync_rev        bigint      not null default 1,
  sync_seq        bigint      not null default 0,
  sync_device     text        not null default '',
  sync_at         timestamptz not null default now(),
  deleted_at      timestamptz,
  primary key (user_id, id),
  unique (user_id, key)
);

-- --- Indizes -----------------------------------------------------------------------------------------------------------

create index tasks_bucket_idx          on public.tasks (user_id, bucket_id);
create index tasks_event_idx           on public.tasks (user_id, event_id);
create index subtasks_task_idx         on public.subtasks (user_id, task_id);
create index doc_pages_parent_idx      on public.doc_pages (user_id, parent_id);
create index plans_project_idx         on public.plans (user_id, project_id);
create index plan_steps_plan_idx       on public.plan_steps (user_id, plan_id);
create index project_files_project_idx on public.assistant_project_files (user_id, project_id);

-- --- Zugriff, Trigger, Holen-Index: für alle Tabellen gleich -------------------------------------------------------------

do $$
declare
  t text;
begin
  foreach t in array public.sync_tables() loop
    execute format('create index %I on public.%I (user_id, sync_seq)', t || '_pull_idx', t);
    execute format('create trigger sync_touch before insert or update on public.%I for each row execute function public.sync_touch()', t);

    -- Lesen: nur die eigenen Zeilen. Schreiben: nur über `sync_push` (Funktion mit Prüfung), nie direkt von der App.
    execute format('alter table public.%I enable row level security', t);
    execute format('create policy %I on public.%I for select to authenticated using (user_id = (select auth.uid()))', t || '_select_own', t);
    -- Supabase vergibt auf neuen Tabellen standardmäßig alle Rechte an anon und authenticated: zurücknehmen
    execute format('revoke all on public.%I from anon, authenticated', t);
    execute format('grant select on public.%I to authenticated', t);

    execute format('comment on table public.%I is %L', t, 'Wissenszentrum, abgeglichen zwischen Rechnern; siehe supabase/README.md');
  end loop;
end $$;
