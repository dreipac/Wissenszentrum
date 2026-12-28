-- Wissenszentrum: die zwei Funktionen, über die die App abgleicht.
--
--   sync_push(p_device, p_device_name, p_changes)   Warteschlange eines Rechners abliefern
--   sync_pull(p_since, p_limit)                     alles holen, was seit Nummer p_since geändert wurde
--
-- Beide laufen mit den Rechten des Besitzers (security definer) und prüfen selbst: angemeldet, nur die eigenen Zeilen,
-- nur Tabellen aus `sync_tables()`. Spaltennamen kommen aus dem Katalog, nie ungeprüft aus der Anfrage.

-- Nimmt die Warteschlange eines Rechners entgegen. `p_changes` ist ein Array; jedes Element:
--   tbl       Tabelle (aus sync_tables())
--   id        UUID der Zeile
--   base_rev  Fassung (sync_rev), auf der die Änderung beruht; fehlt bei einer neuen Zeile
--   full      die ganze Zeile jetzt, mit ALLEN Spalten der App (fehlende Spalten gelten als null); nicht nötig bei `deleted`
--   patch     nur die Spalten, die dieser Rechner geändert hat (für `merge`)
--   merge     true: wurde die Zeile inzwischen woanders geändert, gelten nur die Spalten aus `patch`
--   deleted   true: Zeile löschen (Löschmarke)
--
-- Antwort: ein Array in derselben Reihenfolge, je Element
--   tbl, id
--   status    ok | merged | conflict | resurrected | error
--   rev, seq  Fassung und Nummer der Zeile auf dem Server danach
--   deleted   ob die Zeile auf dem Server gelöscht ist
--   row       bei merged und conflict die Zeile, wie sie jetzt auf dem Server steht
--   error     Text bei `error` (nur diese Änderung ist gescheitert, die übrigen sind verarbeitet)
--
-- Regeln:
--   - Passt base_rev, wird die Änderung übernommen.
--   - Hat ein anderer Rechner die Zeile inzwischen geändert: mit `merge` gelten die Spalten aus `patch`, sonst `conflict`
--     (der Server ändert nichts; die App behält den Stand des Servers und legt die eigene Fassung als Kopie an).
--   - Eine Löschung gilt nur, wenn niemand sonst die Zeile geändert hat, sonst `conflict`.
--   - Eine Änderung an einer gelöschten Zeile stellt sie wieder her (`resurrected`): Bearbeiten schlägt Löschen.
--   - Dieselbe Änderung noch einmal (die Antwort ging verloren) ergibt `ok` ohne neue Fassung.
--   - Verweise auf Zeilen, die der Server noch nicht kennt, lehnt der Fremdschlüssel ab (`error`): die App schickt
--     Eltern vor Kindern und versucht es später erneut.
create function public.sync_push(p_device text, p_device_name text, p_changes jsonb)
returns jsonb
language plpgsql
security definer
set search_path = ''
as $$
declare
  v_user    uuid := auth.uid();
  v_ignore  text[] := public.sync_meta_columns() || array['deleted_at'];
  c         jsonb;
  v_tbl     text;
  v_id      uuid;
  v_base    bigint;
  v_merge   boolean;
  v_del     boolean;
  v_patch   jsonb;
  v_full    jsonb;
  v_cols    text[];
  v_pcols   text[];
  v_list    text;
  cur       jsonb;
  v_norm    jsonb;
  v_new     jsonb;
  v_status  text;
  v_err     text;
  v_deleted boolean;
  v_out     jsonb := '[]'::jsonb;
begin
  if v_user is null then
    raise exception 'nicht angemeldet' using errcode = '28000';
  end if;
  if p_device is null or char_length(p_device) not between 1 and 64 then
    raise exception 'ungültige Geräte-ID' using errcode = '22023';
  end if;
  if p_changes is null or jsonb_typeof(p_changes) <> 'array' then
    raise exception 'p_changes muss ein Array sein' using errcode = '22023';
  end if;
  if jsonb_array_length(p_changes) > 500 then
    raise exception 'höchstens 500 Änderungen je Aufruf' using errcode = '22023';
  end if;

  -- Ein Nutzer wird nie gleichzeitig bedient: So werden die Nummern in der Reihenfolge sichtbar, in der sie vergeben
  -- werden, und kein Rechner überspringt beim Holen eine spät eingetroffene Änderung.
  perform pg_advisory_xact_lock(hashtextextended(v_user::text, 0));

  insert into public.sync_devices (user_id, device_id, name)
  values (v_user, p_device, left(coalesce(p_device_name, ''), 120))
  on conflict (user_id, device_id) do update
    set last_seen = now(),
        name = case when excluded.name <> '' then excluded.name else public.sync_devices.name end;

  perform set_config('wz.device', p_device, true);

  for c in select e from jsonb_array_elements(p_changes) as t (e) loop
    v_tbl := null; v_id := null; v_status := null; v_err := null; v_new := null; v_deleted := false;

    -- Jede Änderung für sich: scheitert eine (zum Beispiel wegen eines unbekannten Verweises), bleiben die anderen gültig
    begin
      v_tbl := c ->> 'tbl';
      if v_tbl is null or v_tbl <> all (public.sync_tables()) then
        raise exception 'unbekannte Tabelle: %', coalesce(v_tbl, '(leer)');
      end if;
      v_id := (c ->> 'id')::uuid;
      if v_id is null then
        raise exception 'id fehlt';
      end if;
      v_base  := (c ->> 'base_rev')::bigint;
      v_merge := coalesce((c ->> 'merge')::boolean, false);
      v_del   := coalesce((c ->> 'deleted')::boolean, false);
      v_patch := coalesce(c -> 'patch', '{}'::jsonb);
      v_full  := c -> 'full';
      if jsonb_typeof(v_patch) <> 'object' then
        raise exception 'patch muss ein Objekt sein';
      end if;
      if not v_del and (v_full is null or jsonb_typeof(v_full) <> 'object') then
        raise exception 'full fehlt';
      end if;
      if v_full is not null and jsonb_typeof(v_full) = 'object' then
        v_full := v_full || jsonb_build_object('user_id', v_user, 'id', v_id);  -- der Besitzer kommt nie aus der Anfrage
      end if;

      v_cols := public.sync_columns(v_tbl);
      select string_agg(quote_ident(x), ', ' order by n) into v_list from unnest(v_cols) with ordinality as u (x, n);

      execute format('select to_jsonb(t) from public.%I t where t.user_id = $1 and t.id = $2 for update', v_tbl)
        into cur using v_user, v_id;

      if cur is null then
        if v_del then
          v_status := 'ok';  -- der Server hat die Zeile nie gesehen: nichts zu löschen
        else
          execute format(
            'insert into public.%1$I as t (user_id, id, %2$s) select user_id, id, %2$s from jsonb_populate_record(null::public.%1$I, $1) returning to_jsonb(t)',
            v_tbl, v_list) into v_new using v_full;
          v_status := 'ok';
        end if;

      elsif v_del then
        if cur ->> 'deleted_at' is not null then
          v_new := cur;
          v_status := 'ok';  -- schon gelöscht, auch bei Wiederholung
        elsif v_base is not distinct from (cur ->> 'sync_rev')::bigint then
          execute format('update public.%I t set deleted_at = now() where t.user_id = $1 and t.id = $2 returning to_jsonb(t)', v_tbl)
            into v_new using v_user, v_id;
          v_status := 'ok';
        else
          v_new := cur;
          v_status := 'conflict';  -- inzwischen woanders bearbeitet: Bearbeiten schlägt Löschen
        end if;

      elsif cur ->> 'deleted_at' is not null then
        execute format(
          'update public.%1$I t set (%2$s) = (select %2$s from jsonb_populate_record(null::public.%1$I, $1)), deleted_at = null where t.user_id = $2 and t.id = $3 returning to_jsonb(t)',
          v_tbl, v_list) into v_new using v_full, v_user, v_id;
        v_status := 'resurrected';

      else
        execute format('select to_jsonb(jsonb_populate_record(null::public.%I, $1))', v_tbl) into v_norm using v_full;

        if (cur - v_ignore) = (v_norm - v_ignore) then
          v_new := cur;
          v_status := 'ok';  -- gleicher Inhalt (Wiederholung): keine neue Fassung

        elsif v_base is not distinct from (cur ->> 'sync_rev')::bigint then
          execute format(
            'update public.%1$I t set (%2$s) = (select %2$s from jsonb_populate_record(null::public.%1$I, $1)) where t.user_id = $2 and t.id = $3 returning to_jsonb(t)',
            v_tbl, v_list) into v_new using v_full, v_user, v_id;
          v_status := 'ok';

        elsif v_merge then
          select array_agg(k order by k) into v_pcols from jsonb_object_keys(v_patch) as k;
          if v_pcols is null then
            v_new := cur;
            v_status := 'ok';
          else
            if exists (select 1 from unnest(v_pcols) as k where k <> all (v_cols)) then
              raise exception 'patch enthält unbekannte Spalten: %', array_to_string(v_pcols, ', ');
            end if;
            select string_agg(quote_ident(x), ', ' order by x) into v_list from unnest(v_pcols) as x;
            execute format(
              'update public.%1$I t set (%2$s) = (select %2$s from jsonb_populate_record(null::public.%1$I, $1)) where t.user_id = $2 and t.id = $3 returning to_jsonb(t)',
              v_tbl, v_list) into v_new using v_patch, v_user, v_id;
            v_status := case when (v_new ->> 'sync_rev') = (cur ->> 'sync_rev') then 'ok' else 'merged' end;
          end if;

        else
          v_new := cur;
          v_status := 'conflict';
        end if;
      end if;

      v_deleted := coalesce(v_new ->> 'deleted_at', '') <> '' or (v_del and v_status = 'ok');

    exception when others then
      v_status := 'error';
      v_err := sqlerrm;
      v_new := null;
    end;

    v_out := v_out || jsonb_build_array(jsonb_build_object(
      'tbl',     v_tbl,
      'id',      v_id,
      'status',  v_status,
      'rev',     (v_new ->> 'sync_rev')::bigint,
      'seq',     (v_new ->> 'sync_seq')::bigint,
      'deleted', v_deleted,
      'row',     case when v_status in ('merged', 'conflict') then v_new end,
      'error',   v_err
    ));
  end loop;

  return v_out;
end;
$$;

revoke all on function public.sync_push(text, text, jsonb) from public, anon;
grant execute on function public.sync_push(text, text, jsonb) to authenticated;

-- Holt die Änderungen seit Nummer `p_since` (0 = alles), über alle Tabellen nach Nummer geordnet, höchstens `p_limit`.
-- Antwort: { rows: [{ tbl, row }], next: <Nummer der letzten Zeile>, more: <gibt es noch mehr> }
-- `row` ist die ganze Zeile mit Verwaltungsspalten; Gelöschtes hat `deleted_at`. Die App merkt sich `next`.
-- Die App holt mit etwas Überlappung (zum Beispiel ab `next - 100`), das ist unschädlich: Zeilen anzuwenden ist wiederholbar.
create function public.sync_pull(p_since bigint default 0, p_limit integer default 500)
returns jsonb
language plpgsql
security definer
stable
set search_path = ''
as $$
declare
  v_user  uuid := auth.uid();
  v_limit integer := least(greatest(coalesce(p_limit, 500), 1), 1000);
  v_union text;
  v_rows  jsonb;
begin
  if v_user is null then
    raise exception 'nicht angemeldet' using errcode = '28000';
  end if;

  select string_agg(
           format('select %L::text as tbl, t.sync_seq as seq, to_jsonb(t) as row from public.%I t where t.user_id = $1 and t.sync_seq > $2', x, x),
           ' union all ')
    into v_union
    from unnest(public.sync_tables()) as x;

  execute format(
    'select coalesce(jsonb_agg(jsonb_build_object(''tbl'', tbl, ''row'', row) order by seq), ''[]''::jsonb) from (select * from (%s) u order by seq limit $3) q',
    v_union) into v_rows using v_user, coalesce(p_since, 0), v_limit;

  return jsonb_build_object(
    'rows', v_rows,
    'next', coalesce((select max((e -> 'row' ->> 'sync_seq')::bigint) from jsonb_array_elements(v_rows) as e), coalesce(p_since, 0)),
    'more', jsonb_array_length(v_rows) = v_limit
  );
end;
$$;

revoke all on function public.sync_pull(bigint, integer) from public, anon;
grant execute on function public.sync_pull(bigint, integer) to authenticated;
