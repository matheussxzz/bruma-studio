import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";

export interface SegmentedOption<T extends string | number> {
  value: T;
  label: string;
  badge?: string;
  disabled?: boolean;
}

export interface AppleSegmentedProps<T extends string | number> {
  options: SegmentedOption<T>[];
  value: T;
  onChange: (value: T) => void;
  size?: "sm" | "md";
  fullWidth?: boolean;
  ariaLabel?: string;
}

export function AppleSegmented<T extends string | number>({
  options,
  value,
  onChange,
  size = "md",
  fullWidth = false,
  ariaLabel,
}: AppleSegmentedProps<T>) {
  const rootRef = useRef<HTMLDivElement | null>(null);
  const btnRefs = useRef<(HTMLButtonElement | null)[]>([]);
  const [pill, setPill] = useState<{ left: number; width: number; ready: boolean }>({
    left: 2,
    width: 0,
    ready: false,
  });

  const activeIdx = Math.max(
    0,
    options.findIndex((o) => o.value === value)
  );

  const measure = useCallback(() => {
    const btn = btnRefs.current[activeIdx];
    const root = rootRef.current;
    if (!btn || !root) return;
    setPill({
      left: btn.offsetLeft,
      width: btn.offsetWidth,
      ready: btn.offsetWidth > 0,
    });
  }, [activeIdx]);

  useLayoutEffect(() => {
    measure();
  }, [measure, options.length]);

  useEffect(() => {
    const root = rootRef.current;
    if (!root || typeof ResizeObserver === "undefined") return;
    const ro = new ResizeObserver(() => measure());
    ro.observe(root);
    return () => ro.disconnect();
  }, [measure]);

  return (
    <div
      ref={rootRef}
      role="radiogroup"
      aria-label={ariaLabel}
      className={`apple-segmented ${size} ${fullWidth ? "full" : ""}`}
    >
      {pill.ready && (
        <div
          aria-hidden="true"
          className="apple-segmented-pill"
          style={{
            width: `${pill.width}px`,
            transform: `translate3d(${pill.left}px, 0, 0)`,
          }}
        />
      )}
      {options.map((opt, idx) => {
        const active = opt.value === value;
        return (
          <button
            key={String(opt.value)}
            ref={(el) => {
              btnRefs.current[idx] = el;
            }}
            type="button"
            role="radio"
            aria-checked={active}
            disabled={opt.disabled}
            className={`apple-segmented-btn ${active ? "active" : ""}`}
            onClick={() => {
              if (!opt.disabled && opt.value !== value) {
                onChange(opt.value);
              }
            }}
          >
            <span>{opt.label}</span>
            {opt.badge && <span className="apple-segmented-badge mono">{opt.badge}</span>}
          </button>
        );
      })}
    </div>
  );
}
