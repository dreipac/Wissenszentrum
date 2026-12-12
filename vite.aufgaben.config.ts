import { defineConfig, type Plugin } from "vite";
import react from "@vitejs/plugin-react";

/** Packt Skript und Stile in die HTML-Datei selbst, damit sie als einzelne Datei ohne Server und Installation läuft. */
function singleFile(): Plugin {
  return {
    name: "wz-single-file",
    enforce: "post",
    generateBundle(_options, bundle) {
      const page = Object.values(bundle).find((f) => f.type === "asset" && f.fileName.endsWith(".html"));
      if (!page || page.type !== "asset") return;
      let html = String(page.source);

      for (const [name, file] of Object.entries(bundle)) {
        const escaped = name.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
        if (file.type === "chunk" && file.isEntry) {
          // Ein </script im Code würde das Skript vorzeitig beenden
          const code = file.code.replace(/<\/script/gi, "<\\/script");
          html = html.replace(new RegExp(`<script[^>]*src="[^"]*${escaped}"[^>]*></script>`), () => `<script type="module">\n${code}\n</script>`);
          delete bundle[name];
        } else if (file.type === "asset" && name.endsWith(".css")) {
          html = html.replace(new RegExp(`<link[^>]*href="[^"]*${escaped}"[^>]*>`), () => `<style>\n${String(file.source)}\n</style>`);
          delete bundle[name];
        }
      }
      page.source = html;
    },
  };
}

// Eigenständige Aufgaben-Seite: npm run build:aufgaben → dist-aufgaben/aufgaben.html
export default defineConfig({
  plugins: [react(), singleFile()],
  base: "./",
  // Das Symbol steckt in der Datei selbst; der Ordner public (App-Symbol) wird nicht mitkopiert
  publicDir: false,
  define: { "import.meta.env.VITE_STANDALONE": JSON.stringify("1") },
  build: {
    outDir: "dist-aufgaben",
    emptyOutDir: true,
    cssCodeSplit: false,
    assetsInlineLimit: 100_000_000,
    modulePreload: false,
    rolldownOptions: {
      input: "aufgaben.html",
      output: { codeSplitting: false },
    },
  },
});
