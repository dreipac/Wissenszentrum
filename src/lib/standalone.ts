/**
 * `true` in der eigenständigen Aufgaben-Seite (npm run build:aufgaben): eine einzelne HTML-Datei ohne Backend, die nur
 * den Aufgaben-Teil enthält. Die volle App kennt diesen Schalter nicht und verhält sich wie immer.
 */
export const standalone = import.meta.env.VITE_STANDALONE === "1";
