import React from "react";
import ReactDOM from "react-dom/client";
import { AppThemeProvider, applyAppTheme, readAppTheme } from "../lib/appTheme";
import { EditorThemeProvider } from "../lib/editorTheme";
import logo from "../assets/logo.png";
import { boot } from "./fileStore";
import { Shell } from "./Shell";
import "../styles/tokens.css";
import "../styles/global.css";
import "../styles/buttons.css";
import "../App.css";

// Das gewählte Farbschema gilt schon vor dem ersten Bild, damit beim Start nichts aufblitzt
applyAppTheme(readAppTheme());

// Das Symbol der Seite steckt in der Datei selbst, damit auch ohne weitere Dateien alles stimmt
const icon = document.createElement("link");
icon.rel = "icon";
icon.href = logo;
document.head.appendChild(icon);

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <AppThemeProvider>
      <EditorThemeProvider>
        <Shell />
      </EditorThemeProvider>
    </AppThemeProvider>
  </React.StrictMode>,
);

void boot();
