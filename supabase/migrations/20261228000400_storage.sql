-- Wissenszentrum: Dateien (Bilder in Seiten, Anhänge) liegen nicht in den Tabellen, sondern im Storage.
--
-- Der Name einer Datei ist `<user_id>/<sha256 des Inhalts>`. Gleicher Inhalt ergibt gleichen Namen: Dasselbe Bild wird
-- nur einmal gespeichert, und ein Rechner, der es schon hat, lädt es nicht noch einmal hoch. Die Zeile in `doc_images`
-- bzw. `attachments` trägt Typ, Größe und die Prüfsumme.
--
-- Der Bucket ist privat. Nutzer sehen und schreiben nur Dateien unter ihrer eigenen Nutzer-ID.

insert into storage.buckets (id, name, public, file_size_limit)
values ('sync-files', 'sync-files', false, 26214400)  -- 25 MB, wie die Grenze je Anhang in der App
on conflict (id) do nothing;

create policy sync_files_select_own on storage.objects
  for select to authenticated
  using (bucket_id = 'sync-files' and (storage.foldername(name))[1] = (select auth.uid())::text);

create policy sync_files_insert_own on storage.objects
  for insert to authenticated
  with check (bucket_id = 'sync-files' and (storage.foldername(name))[1] = (select auth.uid())::text);

-- Löschen (Aufräumen nicht mehr verwendeter Dateien) ist für später vorgesehen
create policy sync_files_delete_own on storage.objects
  for delete to authenticated
  using (bucket_id = 'sync-files' and (storage.foldername(name))[1] = (select auth.uid())::text);
