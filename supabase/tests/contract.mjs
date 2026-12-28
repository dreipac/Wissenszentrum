// Vertrag zwischen der App (Rust) und den SQL-Funktionen: Die Änderungen, die die App tatsächlich sendet, gehen durch das
// echte `sync_push`; was `sync_pull` zurückgibt, spielt die App wieder ein. Fängt Abweichungen bei Spaltennamen und -typen.
//   npm run test:contract        (braucht Rust; kompiliert beim ersten Mal)
import { PGlite } from "@electric-sql/pglite";
import { spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const root = join(here, "..", "..");
const dir = mkdtempSync(join(tmpdir(), "wz-contract-"));

const cargo = (test) => {
  const r = spawnSync("cargo", ["test", "--manifest-path", join(root, "src-tauri", "Cargo.toml"), "--lib", test, "--", "--exact"], {
    env: { ...process.env, WZ_CONTRACT_DIR: dir },
    encoding: "utf8",
  });
  if (r.status !== 0) {
    console.error(r.stdout, r.stderr);
    process.exit(1);
  }
};

cargo("syncer::tests::contract_export");
const changes = JSON.parse(readFileSync(join(dir, "changes.json"), "utf8"));
console.log(`ok  App hat ${changes.length} Änderungen erzeugt`);

const db = new PGlite();
await db.exec(readFileSync(join(here, "00_stubs.sql"), "utf8"));
for (const f of readdirSync(join(here, "..", "migrations")).filter((f) => f.endsWith(".sql")).sort()) {
  await db.exec(readFileSync(join(here, "..", "migrations", f), "utf8"));
}
await db.exec("set role authenticated; select test.login('a');");
const pushed = (await db.query("select public.sync_push($1, 'Vertrag', $2::jsonb) as r", ["contract-device", JSON.stringify(changes)])).rows[0].r;
const bad = pushed.filter((o) => o.status !== "ok");
if (bad.length) {
  console.error("sync_push hat Änderungen der App nicht angenommen:", JSON.stringify(bad, null, 2));
  process.exit(1);
}
console.log(`ok  sync_push nimmt alle ${pushed.length} Änderungen an`);

const pulled = (await db.query("select public.sync_pull(0, 1000) as r")).rows[0].r;
writeFileSync(join(dir, "pull.json"), JSON.stringify(pulled));
console.log(`ok  sync_pull liefert ${pulled.rows.length} Zeilen`);

cargo("syncer::tests::contract_import");
console.log("ok  die App spielt die Antwort von sync_pull ein");
await db.close();
