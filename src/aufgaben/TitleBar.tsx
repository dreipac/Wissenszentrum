import type { ReactNode } from "react";
import { Logo } from "../components/ui/Logo";

/**
 * Die Titelleiste der App ohne Fenstersteuerung: die Seite läuft im Browser, dessen Fenster kümmert sich darum.
 * Aussehen und Abstände kommen aus components/layout/TitleBar.css.
 */
export function TitleBar({ left, right }: { left?: ReactNode; right?: ReactNode }) {
  return (
    <header className="titlebar">
      <div className="titlebar-brand">
        <Logo size={20} className="brand-logo" />
        <span className="brand-name">Wissenszentrum</span>
        {left}
      </div>
      <div className="titlebar-end">{right}</div>
    </header>
  );
}
