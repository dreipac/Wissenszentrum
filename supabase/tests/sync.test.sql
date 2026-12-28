-- Tests der Abgleich-Funktionen. Läuft nach 00_stubs.sql und allen Migrationen (siehe run.mjs).
-- Jeder `assert` nennt im Text, was geprüft wird.

set role authenticated;

-- 1. Neue Zeilen, Eltern vor Kindern; Booleans kommen als Booleans an
do $$
declare r jsonb;
begin
  perform test.login('a');
  r := public.sync_push('pc', 'PC Zuhause', jsonb_build_array(
    jsonb_build_object('tbl', 'buckets', 'id', 'b0000000-0000-0000-0000-000000000001',
      'full', jsonb_build_object('name', 'Backlog', 'position', 0, 'created_at', '2026-01-01 08:00:00', 'on_complete_bucket_id', null, 'color', '')),
    jsonb_build_object('tbl', 'tasks', 'id', 'a0000000-0000-0000-0000-000000000001',
      'full', jsonb_build_object('bucket_id', 'b0000000-0000-0000-0000-000000000001', 'title', 'Eins', 'description', '', 'priority', 'medium',
        'due_date', null, 'done', false, 'position', 0, 'created_at', '2026-01-01 08:00:00', 'updated_at', '2026-01-01 08:00:00',
        'completed_at', null, 'show_subtasks', false, 'start_date', null, 'show_description', false, 'event_id', null, 'event_offset', null))));
  assert r -> 0 ->> 'status' = 'ok' and (r -> 0 ->> 'rev')::int = 1, 'neue Zeile (Bucket): ' || r::text;
  assert r -> 1 ->> 'status' = 'ok' and (r -> 1 ->> 'rev')::int = 1, 'neue Zeile (Aufgabe): ' || r::text;
  assert (r -> 0 ->> 'seq')::bigint < (r -> 1 ->> 'seq')::bigint, 'Nummern in Reihenfolge: ' || r::text;
  assert (select done from public.tasks where id = 'a0000000-0000-0000-0000-000000000001') = false, 'Boolean gespeichert';
end $$;

-- 2. Änderung auf aktueller Fassung, 3. Wiederholung, 4. Konflikt, 5. Zusammenführen
do $$
declare r jsonb; s2 bigint;
begin
  perform test.login('a');
  r := test.push('pc', jsonb_build_object('tbl', 'tasks', 'id', 'a0000000-0000-0000-0000-000000000001', 'base_rev', 1, 'full', test.task('Zwei')));
  assert r ->> 'status' = 'ok' and (r ->> 'rev')::int = 2, 'Änderung: ' || r::text;
  s2 := (r ->> 'seq')::bigint;

  r := test.push('pc', jsonb_build_object('tbl', 'tasks', 'id', 'a0000000-0000-0000-0000-000000000001', 'base_rev', 1, 'full', test.task('Zwei')));
  assert r ->> 'status' = 'ok' and (r ->> 'rev')::int = 2 and (r ->> 'seq')::bigint = s2, 'Wiederholung ergibt keine neue Fassung: ' || r::text;

  r := test.push('laptop', jsonb_build_object('tbl', 'tasks', 'id', 'a0000000-0000-0000-0000-000000000001', 'base_rev', 1, 'full', test.task('Drei')));
  assert r ->> 'status' = 'conflict', 'Konflikt: ' || r::text;
  assert r -> 'row' ->> 'title' = 'Zwei', 'Serverstand bleibt und kommt zurück: ' || r::text;
  assert (select title from public.tasks where id = 'a0000000-0000-0000-0000-000000000001') = 'Zwei', 'nichts überschrieben';

  r := test.push('laptop', jsonb_build_object('tbl', 'tasks', 'id', 'a0000000-0000-0000-0000-000000000001', 'base_rev', 1, 'merge', true,
         'full', test.task('Eins', true), 'patch', jsonb_build_object('done', true)));
  assert r ->> 'status' = 'merged', 'merge: ' || r::text;
  assert r -> 'row' ->> 'title' = 'Zwei' and (r -> 'row' ->> 'done')::boolean, 'beide Änderungen bleiben: ' || r::text;
  assert (select sync_device from public.tasks where id = 'a0000000-0000-0000-0000-000000000001') = 'laptop', 'Gerät festgehalten';
end $$;

-- 6. Löschen, 7. Wiederherstellen, 8. Unbekanntes löschen
do $$
declare r jsonb; rev bigint;
begin
  perform test.login('a');
  r := test.push('pc', jsonb_build_object('tbl', 'tasks', 'id', 'a0000000-0000-0000-0000-000000000001', 'base_rev', 2, 'deleted', true));
  assert r ->> 'status' = 'conflict' and not (r ->> 'deleted')::boolean, 'Löschen auf veralteter Fassung: ' || r::text;

  select sync_rev into rev from public.tasks where id = 'a0000000-0000-0000-0000-000000000001';
  r := test.push('pc', jsonb_build_object('tbl', 'tasks', 'id', 'a0000000-0000-0000-0000-000000000001', 'base_rev', rev, 'deleted', true));
  assert r ->> 'status' = 'ok' and (r ->> 'deleted')::boolean, 'Löschen: ' || r::text;
  assert (select deleted_at is not null from public.tasks where id = 'a0000000-0000-0000-0000-000000000001'), 'Löschmarke gesetzt, Zeile bleibt';

  r := test.push('pc', jsonb_build_object('tbl', 'tasks', 'id', 'a0000000-0000-0000-0000-000000000001', 'base_rev', 1, 'deleted', true));
  assert r ->> 'status' = 'ok' and (r ->> 'deleted')::boolean, 'Löschen wiederholt: ' || r::text;

  r := test.push('laptop', jsonb_build_object('tbl', 'tasks', 'id', 'a0000000-0000-0000-0000-000000000001', 'base_rev', 3, 'full', test.task('Zurück')));
  assert r ->> 'status' = 'resurrected' and not (r ->> 'deleted')::boolean, 'Bearbeiten schlägt Löschen: ' || r::text;

  r := test.push('pc', jsonb_build_object('tbl', 'tasks', 'id', 'a0000000-0000-0000-0000-0000000000ff', 'deleted', true));
  assert r ->> 'status' = 'ok' and (r ->> 'deleted')::boolean, 'Unbekannte Zeile löschen: ' || r::text;
  assert not exists (select 1 from public.tasks where id = 'a0000000-0000-0000-0000-0000000000ff'), 'dafür entsteht keine Zeile';
end $$;

-- 9. Eine fehlerhafte Änderung lässt die anderen gelten; 10. unbekannte Tabelle; 11. unbekannte Spalte im Patch
do $$
declare r jsonb;
begin
  perform test.login('a');
  r := public.sync_push('pc', '', jsonb_build_array(
    jsonb_build_object('tbl', 'buckets', 'id', 'b0000000-0000-0000-0000-000000000002', 'full',
      jsonb_build_object('name', 'Gut 1', 'position', 1, 'created_at', 'x', 'on_complete_bucket_id', null, 'color', '')),
    jsonb_build_object('tbl', 'subtasks', 'id', '51000000-0000-0000-0000-000000000001', 'full',
      jsonb_build_object('task_id', 'a0000000-0000-0000-0000-0000000000ee', 'title', 'Waise', 'done', false, 'position', 0)),
    jsonb_build_object('tbl', 'buckets', 'id', 'b0000000-0000-0000-0000-000000000003', 'full',
      jsonb_build_object('name', 'Gut 2', 'position', 2, 'created_at', 'x', 'on_complete_bucket_id', null, 'color', '')),
    jsonb_build_object('tbl', 'trades', 'id', 'b0000000-0000-0000-0000-000000000009', 'full', '{}'::jsonb),
    jsonb_build_object('tbl', 'tasks', 'id', 'a0000000-0000-0000-0000-000000000001', 'base_rev', 1, 'merge', true,
      'full', test.task('X'), 'patch', jsonb_build_object('gibt_es_nicht', 1))));
  assert r -> 0 ->> 'status' = 'ok', 'erste gut: ' || r::text;
  assert r -> 1 ->> 'status' = 'error' and r -> 1 ->> 'error' like '%foreign key%', 'Waise abgelehnt: ' || r::text;
  assert r -> 2 ->> 'status' = 'ok', 'dritte trotzdem gespeichert: ' || r::text;
  assert r -> 3 ->> 'status' = 'error' and r -> 3 ->> 'error' like 'unbekannte Tabelle%', 'unbekannte Tabelle: ' || r::text;
  assert r -> 4 ->> 'status' = 'error' and r -> 4 ->> 'error' like '%unbekannte Spalten%', 'unbekannte Spalte: ' || r::text;
  assert exists (select 1 from public.buckets where id = 'b0000000-0000-0000-0000-000000000003'), 'Zeile nach dem Fehler vorhanden';
  assert not exists (select 1 from public.subtasks), 'Waise nicht gespeichert';
end $$;

-- 12. Weitere Tabellen: Prüfsumme wird geprüft, Einstellungen sind je Schlüssel einmalig, Diagramm-Text bleibt Text
do $$
declare r jsonb;
begin
  perform test.login('a');
  r := public.sync_push('pc', '', jsonb_build_array(
    jsonb_build_object('tbl', 'attachments', 'id', 'f0000000-0000-0000-0000-000000000001', 'full',
      jsonb_build_object('name', 'a.pdf', 'mime', 'application/pdf', 'size', 10, 'sha256', 'zzz', 'created_at', 'x')),
    jsonb_build_object('tbl', 'attachments', 'id', 'f0000000-0000-0000-0000-000000000002', 'full',
      jsonb_build_object('name', 'b.pdf', 'mime', 'application/pdf', 'size', 10, 'sha256', repeat('ab', 32), 'created_at', 'x')),
    jsonb_build_object('tbl', 'settings', 'id', '50000000-0000-0000-0000-000000000001', 'full', jsonb_build_object('key', 'profile_first_name', 'value', 'Armin')),
    jsonb_build_object('tbl', 'settings', 'id', '50000000-0000-0000-0000-000000000002', 'full', jsonb_build_object('key', 'profile_first_name', 'value', 'Anderer')),
    jsonb_build_object('tbl', 'diagrams', 'id', 'd0000000-0000-0000-0000-000000000001', 'full',
      jsonb_build_object('title', 'Org', 'updated_at', 'x', 'doc', '{"nodes":[],"edges":[]}'))));
  assert r -> 0 ->> 'status' = 'error', 'ungültige Prüfsumme: ' || r::text;
  assert r -> 1 ->> 'status' = 'ok', 'gültige Prüfsumme: ' || r::text;
  assert r -> 2 ->> 'status' = 'ok', 'Einstellung: ' || r::text;
  assert r -> 3 ->> 'status' = 'error', 'derselbe Schlüssel mit anderer ID: ' || r::text;
  assert r -> 4 ->> 'status' = 'ok', 'Diagramm: ' || r::text;
  assert (select doc from public.diagrams) = '{"nodes":[],"edges":[]}', 'Diagramm-Text unverändert';
end $$;

-- 13. Holen: alle Tabellen, nach Nummer, Fortsetzen ab `next`, Begrenzung
do $$
declare p jsonb; q jsonb; seqs bigint[]; nxt bigint;
begin
  perform test.login('a');
  p := public.sync_pull(0, 1000);
  assert not (p ->> 'more')::boolean, 'alles in einem Zug';
  assert (select count(distinct e ->> 'tbl') from jsonb_array_elements(p -> 'rows') e) >= 4, 'mehrere Tabellen: ' || p::text;
  select array_agg((e -> 'row' ->> 'sync_seq')::bigint) into seqs from jsonb_array_elements(p -> 'rows') e;
  assert seqs = (select array_agg(x order by x) from unnest(seqs) x), 'aufsteigend nach Nummer';
  assert (p ->> 'next')::bigint = seqs[array_length(seqs, 1)], 'next ist die letzte Nummer';
  assert exists (select 1 from jsonb_array_elements(p -> 'rows') e where e ->> 'tbl' = 'tasks' and (e -> 'row' ->> 'done') = 'false'), 'Booleans als JSON-Boolean';

  q := public.sync_pull((p ->> 'next')::bigint, 1000);
  assert jsonb_array_length(q -> 'rows') = 0 and (q ->> 'next')::bigint = (p ->> 'next')::bigint, 'danach nichts mehr';

  q := public.sync_pull(0, 3);
  assert jsonb_array_length(q -> 'rows') = 3 and (q ->> 'more')::boolean, 'Begrenzung: ' || q::text;
  nxt := (q ->> 'next')::bigint;
  q := public.sync_pull(nxt, 3);
  assert (q -> 'rows' -> 0 -> 'row' ->> 'sync_seq')::bigint > nxt, 'Fortsetzen ohne Wiederholung';
end $$;

-- 14. Geräte
do $$
begin
  perform test.login('a');
  assert (select count(*) from public.sync_devices) = 2, 'zwei Geräte';
  assert (select name from public.sync_devices where device_id = 'pc') = 'Rechner pc', 'Gerätename: der letzte nicht leere gilt, ein leerer löscht ihn nicht';
  assert (select name from public.sync_devices where device_id = 'laptop') = 'Rechner laptop', 'Gerätename';
end $$;

-- 15. Ein anderer Nutzer sieht nichts davon, kann dieselben IDs verwenden, aber nicht auf fremde Zeilen verweisen
do $$
declare r jsonb;
begin
  perform test.login('b');
  assert (select count(*) from public.tasks) = 0 and (select count(*) from public.buckets) = 0, 'Nutzer b sieht keine fremden Zeilen';
  assert (select count(*) from public.sync_devices) = 0, 'Nutzer b sieht keine fremden Geräte';
  assert jsonb_array_length(public.sync_pull(0, 1000) -> 'rows') = 0, 'Nutzer b holt nichts';

  r := test.push('pc', jsonb_build_object('tbl', 'buckets', 'id', 'b0000000-0000-0000-0000-000000000001', 'full',
         jsonb_build_object('name', 'Meiner', 'position', 0, 'created_at', 'x', 'on_complete_bucket_id', null, 'color', '')));
  assert r ->> 'status' = 'ok' and (r ->> 'rev')::int = 1, 'dieselbe ID gehört b als eigene Zeile: ' || r::text;

  r := test.push('pc', jsonb_build_object('tbl', 'tasks', 'id', 'a0000000-0000-0000-0000-0000000000b1', 'full',
         jsonb_set(test.task('Fremd'), '{bucket_id}', '"b0000000-0000-0000-0000-000000000002"')));
  assert r ->> 'status' = 'error', 'kein Verweis auf eine Zeile von Nutzer a: ' || r::text;

  -- Der Besitzer kommt nie aus der Anfrage
  r := test.push('pc', jsonb_build_object('tbl', 'buckets', 'id', 'b0000000-0000-0000-0000-0000000000b2', 'full',
         jsonb_build_object('user_id', '00000000-0000-0000-0000-00000000000a', 'name', 'Untergeschoben', 'position', 0, 'created_at', 'x', 'on_complete_bucket_id', null, 'color', '')));
  assert r ->> 'status' = 'ok', 'user_id aus der Anfrage wird ignoriert: ' || r::text;
  assert (select count(*) from public.buckets) = 2, 'beide Zeilen gehören b';

  perform test.login('a');
  assert (select count(*) from public.buckets where name in ('Meiner', 'Untergeschoben')) = 0, 'Nutzer a sieht b nicht';
end $$;

-- 16. Direkt schreiben ist verboten, ohne Anmeldung geht nichts
do $$
declare ok boolean;
begin
  perform test.login('a');
  ok := false;
  begin
    insert into public.buckets (name) values ('direkt');
  exception when insufficient_privilege then ok := true; end;
  assert ok, 'insert direkt verboten';
  ok := false;
  begin
    update public.buckets set name = 'direkt';
  exception when insufficient_privilege then ok := true; end;
  assert ok, 'update direkt verboten';
  ok := false;
  begin
    delete from public.buckets;
  exception when insufficient_privilege then ok := true; end;
  assert ok, 'delete direkt verboten';
  ok := false;
  begin
    perform nextval('public.sync_seq');
  exception when insufficient_privilege then ok := true; end;
  assert ok, 'Nummernzähler nicht direkt benutzbar';

  perform test.login('');
  ok := false;
  begin
    perform public.sync_push('pc', '', '[]');
  exception when invalid_authorization_specification then ok := true; end;
  assert ok, 'push ohne Anmeldung abgelehnt';
  ok := false;
  begin
    perform public.sync_pull(0, 10);
  exception when invalid_authorization_specification then ok := true; end;
  assert ok, 'pull ohne Anmeldung abgelehnt';
end $$;

-- 17. Änderungen im Dashboard (als Besitzer der Datenbank) bekommen ebenfalls Fassung und Nummer und kommen bei den Rechnern an
reset role;
do $$
declare before_rev bigint; before_seq bigint; after_rev bigint; after_seq bigint; p jsonb;
begin
  select sync_rev, sync_seq into before_rev, before_seq from public.buckets where id = 'b0000000-0000-0000-0000-000000000002';
  update public.buckets set name = 'Im Dashboard geändert' where id = 'b0000000-0000-0000-0000-000000000002';
  select sync_rev, sync_seq into after_rev, after_seq from public.buckets where id = 'b0000000-0000-0000-0000-000000000002';
  assert after_rev = before_rev + 1 and after_seq > before_seq, 'neue Fassung und Nummer bei Änderung im Dashboard';

  update public.buckets set name = 'Im Dashboard geändert' where id = 'b0000000-0000-0000-0000-000000000002';
  assert (select sync_rev from public.buckets where id = 'b0000000-0000-0000-0000-000000000002') = after_rev, 'Änderung ohne neuen Inhalt: keine neue Fassung';

  begin
    update public.buckets set id = gen_random_uuid() where id = 'b0000000-0000-0000-0000-000000000002';
    assert false, 'id ändern müsste scheitern';
  exception when insufficient_privilege then null; end;

  set role authenticated;
  perform test.login('a');
  p := public.sync_pull(before_seq, 1000);
  assert exists (select 1 from jsonb_array_elements(p -> 'rows') e where e -> 'row' ->> 'name' = 'Im Dashboard geändert'), 'Dashboard-Änderung kommt beim Holen an';
  reset role;
end $$;

-- Die Hilfsfunktionen sind von außen nicht aufrufbar, sync_push und sync_pull funktionieren weiter
do $$
declare f text;
begin
  foreach f in array array['public.sync_tables()', 'public.sync_meta_columns()', 'public.sync_columns(text)', 'public.sync_touch()'] loop
    assert not has_function_privilege('anon', f, 'execute'), f || ' darf für anon nicht aufrufbar sein';
    assert not has_function_privilege('authenticated', f, 'execute'), f || ' darf für angemeldete Nutzer nicht direkt aufrufbar sein';
  end loop;
  assert has_function_privilege('authenticated', 'public.sync_push(text, text, jsonb)', 'execute'), 'sync_push bleibt für angemeldete Nutzer';
  assert has_function_privilege('authenticated', 'public.sync_pull(bigint, integer)', 'execute'), 'sync_pull bleibt für angemeldete Nutzer';
  assert not has_function_privilege('anon', 'public.sync_pull(bigint, integer)', 'execute'), 'sync_pull nicht ohne Anmeldung';
end $$;
