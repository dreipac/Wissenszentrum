// Führt die Migrationen und den Test gegen ein Postgres im Arbeitsspeicher aus (PGlite, ohne Installation von Postgres).
//   npm run test:db
import { PGlite } from "@electric-sql/pglite";
import { readFileSync, readdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const migrations = join(here, "..", "migrations");
const db = new PGlite();

const run = async (label, sql) => {
  try {
    await db.exec(sql);
  } catch (e) {
    console.error(`FEHLER in ${label}:\n${e.message}`);
    if (e.position) {
      const pos = Number(e.position);
      console.error(`bei: …${sql.slice(Math.max(0, pos - 120), pos + 80)}…`);
    }
    process.exit(1);
  }
};

await run("00_stubs.sql", readFileSync(join(here, "00_stubs.sql"), "utf8"));
for (const f of readdirSync(migrations).filter((f) => f.endsWith(".sql")).sort()) {
  await run(`migrations/${f}`, readFileSync(join(migrations, f), "utf8"));
  console.log(`ok  ${f}`);
}
await run("sync.test.sql", readFileSync(join(here, "sync.test.sql"), "utf8"));
console.log("ok  sync.test.sql: alle Prüfungen bestanden");
await db.close();
