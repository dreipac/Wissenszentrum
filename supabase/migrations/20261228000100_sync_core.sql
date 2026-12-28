-- Wissenszentrum: Grundlagen des Abgleichs.
--
-- Supabase ist die einzige Wahrheit. Jeder Rechner arbeitet lokal mit seiner SQLite-Datei (auch ohne Internet) und
-- gleicht Zeile für Zeile mit den Tabellen in `public` ab (siehe `…_app_tables.sql`).
--
-- Jede dieser Tabellen trägt dieselben Verwaltungsspalten:
--   user_id      Besitzer (Zugriff nur auf die eigenen Zeilen, RLS)
--   sync_rev     Fassung der Zeile, zählt bei jeder Änderung hoch
--   sync_seq     Nummer aus `sync_seq`: „alles seit Nr. N“ holt neue Änderungen, ohne Uhrzeit der Rechner
--   sync_device  Rechner, der zuletzt geschrieben hat
--   sync_at      Zeitpunkt der letzten Änderung
--   deleted_at   Löschmarke (Zeilen werden nicht wirklich gelöscht, damit andere Rechner das Löschen erfahren)
-- Die ersten vier setzt der Trigger `sync_touch` bei jedem Schreiben, auch bei Änderungen im Dashboard.

-- Geräte: nur für Anzeigen wie „Konflikt von Rechner X“
create table public.sync_devices (
  user_id    uuid        not null references auth.users (id) on delete cascade,
  device_id  text        not null check (char_length(device_id) between 1 and 64),
  name       text        not null default '' check (char_length(name) <= 120),
  first_seen timestamptz not null default now(),
  last_seen  timestamptz not null default now(),
  primary key (user_id, device_id)
);

alter table public.sync_devices enable row level security;
create policy sync_devices_select_own on public.sync_devices
  for select to authenticated
  using (user_id = (select auth.uid()));
revoke all on public.sync_devices from anon, authenticated;
grant select on public.sync_devices to authenticated;

-- Eine Zählung für alle Tabellen.
create sequence public.sync_seq;
revoke all on sequence public.sync_seq from anon, authenticated;

-- Die Tabellen, die abgeglichen werden. Eine neue Tabelle der App wird hier eingetragen
-- (und braucht die Verwaltungsspalten; siehe `…_app_tables.sql`).
create function public.sync_tables() returns text[]
language sql
immutable
set search_path = ''
as $$
  select array[
    'buckets', 'events', 'tasks', 'subtasks', 'notes',
    'doc_pages', 'doc_images', 'attachments', 'diagrams',
    'assistant_projects', 'assistant_project_files', 'plans', 'plan_steps',
    'settings'
  ]::text[]
$$;

-- Die Verwaltungsspalten, die der Server vergibt (ohne `deleted_at`, das auch eine Änderung der Zeile ist)
create function public.sync_meta_columns() returns text[]
language sql
immutable
set search_path = ''
as $$ select array['sync_rev', 'sync_seq', 'sync_device', 'sync_at']::text[] $$;

-- Die Spalten der App einer Tabelle, in Tabellenreihenfolge: ohne Schlüssel (`user_id`, `id`) und Verwaltungsspalten
create function public.sync_columns(p_tbl text) returns text[]
language sql
stable
set search_path = ''
as $$
  select coalesce(array_agg(a.attname::text order by a.attnum), '{}')
    from pg_catalog.pg_attribute a
   where a.attrelid = ('public.' || quote_ident(p_tbl))::regclass
     and a.attnum > 0
     and not a.attisdropped
     and a.attname::text <> all (array['user_id', 'id', 'deleted_at'] || public.sync_meta_columns())
$$;

-- Setzt bei jedem Schreiben Fassung, Nummer, Gerät und Zeit. Eine Änderung ohne neuen Inhalt bleibt ohne Wirkung
-- (keine neue Fassung), damit Wiederholungen keine Wellen auslösen.
create function public.sync_touch() returns trigger
language plpgsql
set search_path = ''
as $$
begin
  if tg_op = 'UPDATE' then
    if new.user_id <> old.user_id or new.id <> old.id then
      raise exception 'user_id und id einer Zeile ändern sich nie' using errcode = '42501';
    end if;
    if (to_jsonb(new) - public.sync_meta_columns()) = (to_jsonb(old) - public.sync_meta_columns()) then
      return old;
    end if;
    new.sync_rev := old.sync_rev + 1;
  else
    new.sync_rev := 1;
  end if;
  new.sync_seq    := nextval('public.sync_seq');
  new.sync_device := coalesce(nullif(current_setting('wz.device', true), ''), '');
  new.sync_at     := now();
  return new;
end;
$$;
