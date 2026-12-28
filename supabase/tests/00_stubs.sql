-- Nachbau des Nötigsten von Supabase für den lokalen Test (Schema auth, Rollen, Storage). Nicht in Supabase ausführen.

do $$ begin
  if not exists (select 1 from pg_roles where rolname = 'anon') then create role anon nologin; end if;
  if not exists (select 1 from pg_roles where rolname = 'authenticated') then create role authenticated nologin; end if;
end $$;

create schema auth;
create table auth.users (id uuid primary key);
create function auth.uid() returns uuid language sql stable as
  $$ select nullif(current_setting('request.jwt.claim.sub', true), '')::uuid $$;
grant usage on schema auth to anon, authenticated;
grant execute on function auth.uid() to anon, authenticated;
grant usage on schema public to anon, authenticated;

create schema storage;
create table storage.buckets (id text primary key, name text not null, public boolean default false, file_size_limit bigint);
create table storage.objects (id uuid primary key default gen_random_uuid(), bucket_id text, name text);
alter table storage.objects enable row level security;
create function storage.foldername(name text) returns text[] language sql immutable as
  $$ select (string_to_array(name, '/'))[1:greatest(array_length(string_to_array(name, '/'), 1) - 1, 0)] $$;

-- Hilfen für die Tests
create schema test;
grant usage on schema test to authenticated, anon;
create function test.login(who text) returns void language sql as
  $$ select set_config('request.jwt.claim.sub',
       case who when 'a' then '00000000-0000-0000-0000-00000000000a'
                when 'b' then '00000000-0000-0000-0000-00000000000b'
                else '' end, false) $$;
create function test.push(device text, change jsonb) returns jsonb language plpgsql as
  $$ begin return public.sync_push(device, 'Rechner ' || device, jsonb_build_array(change)) -> 0; end $$;
grant execute on function test.login(text), test.push(text, jsonb) to authenticated, anon;

-- Aufgabe als Vorlage für die folgenden Tests (alle Spalten)
create function test.task(title text, done boolean default false) returns jsonb language sql immutable as
  $$ select jsonb_build_object('bucket_id', 'b0000000-0000-0000-0000-000000000001', 'title', title, 'description', '', 'priority', 'medium',
       'due_date', null, 'done', done, 'position', 0, 'created_at', '2026-01-01 08:00:00', 'updated_at', '2026-01-01 08:00:00',
       'completed_at', null, 'show_subtasks', false, 'start_date', null, 'show_description', false, 'event_id', null, 'event_offset', null) $$;
grant execute on function test.task(text, boolean) to authenticated;


insert into auth.users (id) values
  ('00000000-0000-0000-0000-00000000000a'),
  ('00000000-0000-0000-0000-00000000000b');
