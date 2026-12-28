-- Die vier Hilfsfunktionen des Abgleichs sind nur für die Funktionen sync_push und sync_pull gedacht (SECURITY DEFINER,
-- laufen mit den Rechten des Besitzers). Von außen muss sie niemand aufrufen können, auch nicht ohne Anmeldung (anon).
revoke all on function public.sync_tables() from public, anon, authenticated;
revoke all on function public.sync_meta_columns() from public, anon, authenticated;
revoke all on function public.sync_columns(text) from public, anon, authenticated;
revoke all on function public.sync_touch() from public, anon, authenticated;
