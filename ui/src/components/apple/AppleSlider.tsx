import { useRef, useState } from "react";

export interface AppleSliderProps {
  label?: string;
  value: number;
  min: number;
  max: number;
  step?: number;
  defaultValue?: number;
  accentColor?: string;
  compact?: boolean;
  disabled?: boolean;
  bipolar?: boolean;
  formatValue?: (value: number) => string;
  onChange: (value: number) => void;
  onCommit?: (value: number) => void;
  ariaLabel?: string;
}

function quantize(raw: number, min: number, max: number, step: number): number {
  const clamped = Math.max(min, Math.min(max, raw));
  const steps = Math.round((clamped - min) / step);
  const val = Math.max(min, Math.min(max, min + steps * step));
  const dec = (step.toString().split(".")[1] ?? "").length;
  return Number(val.toFixed(dec));
}

export function AppleSlider({
  label,
  value,
  min,
  max,
  step = 1,
  defaultValue,
  accentColor = "var(--accent-blue)",
  compact = false,
  disabled = false,
  bipolar = false,
  formatValue,
  onChange,
  onCommit,
  ariaLabel,
}: AppleSliderProps) {
  const trackRef = useRef<HTMLDivElement | null>(null);
  const thumbRef = useRef<HTMLDivElement | null>(null);
  const draggingRef = useRef(false);
  const grabOffsetRef = useRef(0);
  const startValRef = useRef(value);
  const latestValRef = useRef(value);
  const [dragging, setDragging] = useState(false);

  const safeSpan = Math.max(1e-9, max - min);
  const clampedVal = Math.max(min, Math.min(max, value));
  const pct = ((clampedVal - min) / safeSpan) * 100;
  const zeroPct = min < 0 && max > 0 ? ((0 - min) / safeSpan) * 100 : 0;

  const displayText = formatValue
    ? formatValue(clampedVal)
    : Number.isInteger(step)
    ? String(Math.round(clampedVal))
    : clampedVal.toFixed(Math.min(2, (step.toString().split(".")[1] ?? "").length));

  const valueFromClientX = (clientX: number, offsetPx: number): number => {
    const el = trackRef.current;
    if (!el) return clampedVal;
    const rect = el.getBoundingClientRect();
    const x = Math.max(0, Math.min(rect.width, clientX - offsetPx - rect.left));
    const ratio = rect.width > 0 ? x / rect.width : 0;
    return quantize(min + ratio * safeSpan, min, max, step);
  };

  const resetToDefault = () => {
    if (disabled || defaultValue === undefined) return;
    const resetVal = quantize(defaultValue, min, max, step);
    if (resetVal === clampedVal) return;
    latestValRef.current = resetVal;
    onChange(resetVal);
    onCommit?.(resetVal);
  };

  const handlePointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    if (disabled || e.button !== 0) return;
    e.stopPropagation();

    if (e.detail >= 2 && defaultValue !== undefined) {
      e.preventDefault();
      return;
    }

    const track = trackRef.current;
    if (!track) return;
    track.setPointerCapture(e.pointerId);

    let offsetPx = 0;
    if (thumbRef.current) {
      const thumbRect = thumbRef.current.getBoundingClientRect();
      const thumbCenter = thumbRect.left + thumbRect.width / 2;
      if (Math.abs(e.clientX - thumbCenter) <= thumbRect.width * 0.75) {
        offsetPx = e.clientX - thumbCenter;
      }
    }

    grabOffsetRef.current = offsetPx;
    draggingRef.current = true;
    startValRef.current = clampedVal;
    latestValRef.current = clampedVal;
    setDragging(true);

    if (offsetPx === 0) {
      const next = valueFromClientX(e.clientX, 0);
      latestValRef.current = next;
      if (next !== clampedVal) {
        onChange(next);
      }
    }
  };

  const handlePointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!draggingRef.current || disabled) return;
    e.stopPropagation();
    const next = valueFromClientX(e.clientX, grabOffsetRef.current);
    if (next !== latestValRef.current) {
      latestValRef.current = next;
      onChange(next);
    }
  };

  const finishDrag = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!draggingRef.current) return;
    e.stopPropagation();
    draggingRef.current = false;
    setDragging(false);
    try {
      if (trackRef.current?.hasPointerCapture(e.pointerId)) {
        trackRef.current.releasePointerCapture(e.pointerId);
      }
    } catch {
      // ignora se captura já liberada
    }
    if (latestValRef.current !== startValRef.current) {
      onCommit?.(latestValRef.current);
    }
  };

  const handleKeyDown = (e: React.KeyboardEvent<HTMLDivElement>) => {
    if (disabled) return;
    const mult = e.shiftKey ? 10 : 1;
    let next: number | null = null;
    if (e.key === "ArrowRight" || e.key === "ArrowUp") {
      next = quantize(clampedVal + step * mult, min, max, step);
    } else if (e.key === "ArrowLeft" || e.key === "ArrowDown") {
      next = quantize(clampedVal - step * mult, min, max, step);
    } else if (e.key === "Home") {
      next = min;
    } else if (e.key === "End") {
      next = max;
    } else if ((e.key === "Backspace" || e.key === "Delete") && defaultValue !== undefined) {
      next = quantize(defaultValue, min, max, step);
    }
    if (next !== null) {
      e.preventDefault();
      if (next !== clampedVal) {
        onChange(next);
        onCommit?.(next);
      }
    }
  };

  const fillLeftPct = bipolar && min < 0 && max > 0 ? Math.min(zeroPct, pct) : 0;
  const fillWidthPct =
    bipolar && min < 0 && max > 0 ? Math.abs(pct - zeroPct) : pct;

  return (
    <div
      className={`apple-slider ${compact ? "compact" : ""} ${disabled ? "disabled" : ""} ${
        dragging ? "dragging" : ""
      }`}
    >
      {(label || !compact) && (
        <div className="apple-slider-head">
          {label && <span className="apple-slider-label">{label}</span>}
          <span className="apple-slider-val mono">{displayText}</span>
        </div>
      )}

      <div className="apple-slider-row">
        <div
          ref={trackRef}
          className="apple-slider-hit"
          role="slider"
          tabIndex={disabled ? -1 : 0}
          aria-label={ariaLabel ?? label ?? "Controle deslizante"}
          aria-valuemin={min}
          aria-valuemax={max}
          aria-valuenow={clampedVal}
          aria-valuetext={String(displayText)}
          aria-disabled={disabled}
          onPointerDown={handlePointerDown}
          onPointerMove={handlePointerMove}
          onPointerUp={finishDrag}
          onPointerCancel={finishDrag}
          onDoubleClick={(e) => {
            e.stopPropagation();
            resetToDefault();
          }}
          onClick={(e) => e.stopPropagation()}
          onKeyDown={handleKeyDown}
          title={defaultValue !== undefined ? "Arraste ou dê duplo-clique para restaurar padrão" : undefined}
        >
          <div className="apple-slider-track">
            {bipolar && min < 0 && max > 0 && (
              <span className="apple-slider-center-tick" style={{ left: `${zeroPct}%` }} />
            )}
            <div
              className="apple-slider-fill"
              style={{
                left: `${fillLeftPct}%`,
                width: `${fillWidthPct}%`,
                background: accentColor,
              }}
            />
          </div>
          <div
            ref={thumbRef}
            className="apple-slider-thumb"
            style={{
              left: `${pct}%`,
              boxShadow: dragging
                ? `0 0 0 4px color-mix(in srgb, ${accentColor} 28%, transparent), 0 2px 8px rgba(0,0,0,0.45)`
                : undefined,
            }}
          />
        </div>

        {compact && !label && (
          <span className="apple-slider-val compact-val mono">{displayText}</span>
        )}
      </div>
    </div>
  );
}
