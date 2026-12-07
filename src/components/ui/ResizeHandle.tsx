import type { ResizeHandleProps } from "../../lib/useResizable";
import "./ResizeHandle.css";

/**
 * Der Griff am Rand einer Leiste, an dem man sie breiter oder schmaler zieht. Die Leiste braucht `position: relative`
 * (oder absolut); der Griff sitzt auf ihrem Rand. Werte kommen aus `useResizable`.
 */
export function ResizeHandle({ label, dragging, min, max, value, side, onPointerDown, onPointerMove, onPointerUp, onPointerCancel, onKeyDown, onDoubleClick }: ResizeHandleProps) {
  return (
    <div
      className={`resize-handle ${side}${dragging ? " dragging" : ""}`}
      role="separator"
      aria-orientation="vertical"
      aria-label={label}
      aria-valuemin={min}
      aria-valuemax={max}
      aria-valuenow={value}
      tabIndex={0}
      title="Zum Ändern der Breite ziehen, Doppelklick stellt sie zurück"
      onPointerDown={onPointerDown}
      onPointerMove={onPointerMove}
      onPointerUp={onPointerUp}
      onPointerCancel={onPointerCancel}
      onKeyDown={onKeyDown}
      onDoubleClick={onDoubleClick}
    />
  );
}
