import { useEffect, useRef, type CSSProperties, type PointerEvent, type KeyboardEvent } from "react";
import { clamp, type XY } from "./rainScoreModel";

export function XYPad({ title, x, y, value, onChange, onCommit, readout, compact = false, energy = 0 }: {
  title: string; x: string; y: string; value: XY; onChange: (pair: XY) => void; onCommit?: (pair: XY) => void;
  compact?: boolean; energy?: number; readout?: string;
}) {
  const lastPoint = useRef(value);
  function point(event: PointerEvent<HTMLDivElement>): XY {
    const bounds = event.currentTarget.getBoundingClientRect();
    return [clamp((event.clientX - bounds.left) / bounds.width), clamp(1 - (event.clientY - bounds.top) / bounds.height)];
  }
  function preview(event: PointerEvent<HTMLDivElement>) {
    lastPoint.current = point(event);
    onChange(lastPoint.current);
  }
  function keyboard(event: KeyboardEvent<HTMLDivElement>) {
    const delta = event.shiftKey ? .1 : .02;
    const moves: Record<string, XY> = { ArrowLeft: [-delta, 0], ArrowRight: [delta, 0], ArrowUp: [0, delta], ArrowDown: [0, -delta] };
    const move = moves[event.key];
    if (move) {
      event.preventDefault();
      (onCommit ?? onChange)([clamp(value[0] + move[0]), clamp(value[1] + move[1])]);
    }
  }
  return <div className={compact ? "rain-padwrap compact" : "rain-padwrap"}>
    <div className="rain-pad-caption"><strong>{title}</strong><span>{readout ?? (Math.round(value[0] * 100) + " / " + Math.round(value[1] * 100))}</span></div>
    <div className="rain-pad" tabIndex={0} role="group" aria-label={title + ", use as setas para " + x + " e " + y}
      style={{ "--px": value[0] * 100 + "%", "--py": (1 - value[1]) * 100 + "%", "--halo": 9 + energy * 30 + value[1] * 11 + "px" } as CSSProperties}
      onPointerDown={event => {
        if (event.button !== 0) return;
        event.currentTarget.focus();
        event.currentTarget.setPointerCapture(event.pointerId);
        preview(event);
      }}
      onPointerMove={event => { if (event.currentTarget.hasPointerCapture(event.pointerId)) preview(event); }}
      onPointerUp={event => { if (event.currentTarget.hasPointerCapture(event.pointerId)) onCommit?.(point(event)); }}
      onPointerCancel={() => onCommit?.(lastPoint.current)}
      onKeyDown={keyboard}>
      <i className="rain-cross-x" /><i className="rain-cross-y" /><i className="rain-pad-dot" />
      {!compact && <><span className="rain-axis-x">{x}</span><span className="rain-axis-y">{y}</span></>}
    </div>
  </div>;
}

export function Dial({ label, value, min, max, step, initial, unit = "", onChange, logarithmic = false }: {
  label: string; value: number; min: number; max: number; step: number; initial: number; unit?: string; onChange: (value: number) => void; logarithmic?: boolean;
}) {
  const drag = useRef<{ y: number; progress: number } | null>(null);
  const ref = useRef<HTMLDivElement>(null);
  const normalized = logarithmic ? Math.log(value / min) / Math.log(max / min) : (value - min) / (max - min);
  function setNorm(next: number) {
    const part = clamp(next);
    const raw = logarithmic ? min * (max / min) ** part : min + (max - min) * part;
    onChange(Number(clamp(Math.round(raw / step) * step, min, max).toFixed(3)));
  }
  useEffect(() => {
    const element = ref.current;
    const wheel = (event: WheelEvent) => {
      event.preventDefault();
      const raw = value + Math.sign(-event.deltaY) * step * (logarithmic ? Math.max(1, Math.round(value * .025 / step)) : 1);
      onChange(Number(clamp(raw, min, max).toFixed(3)));
    };
    element?.addEventListener("wheel", wheel, { passive: false });
    return () => element?.removeEventListener("wheel", wheel);
  }, [value, step, logarithmic, max, min, onChange]);
  const angle = (-135 + normalized * 270) * Math.PI / 180;
  const text = unit === "Hz" && value >= 1000 ? (value / 1000).toFixed(value >= 10000 ? 1 : 2) + " kHz" :
    (step < 1 ? value.toFixed(1) : String(value)) + (unit ? " " + unit : "");
  return <div className="rain-dial">
    <span>{label}</span>
    <div ref={ref} tabIndex={0} role="slider" aria-label={label} aria-valuemin={min} aria-valuemax={max} aria-valuenow={value} aria-valuetext={text}
      onPointerDown={event => {
        event.currentTarget.focus();
        event.currentTarget.setPointerCapture(event.pointerId);
        drag.current = { y: event.clientY, progress: normalized };
      }}
      onPointerMove={event => {
        if (event.currentTarget.hasPointerCapture(event.pointerId) && drag.current)
          setNorm(drag.current.progress + (drag.current.y - event.clientY) / 155);
      }}
      onDoubleClick={() => onChange(initial)}
      onKeyDown={event => {
        if (event.key === "Home" || event.key === "End") {
          event.preventDefault(); onChange(event.key === "Home" ? min : max);
        } else if (["ArrowDown", "ArrowLeft", "ArrowUp", "ArrowRight"].includes(event.key)) {
          event.preventDefault();
          setNorm(normalized + (["ArrowUp", "ArrowRight"].includes(event.key) ? .025 : -.025));
        }
      }}>
      <svg viewBox="0 0 64 64" aria-hidden="true">
        <path d="M 14 49 A 25 25 0 1 1 50 49" pathLength="100" className="rain-dial-track" />
        <path d="M 14 49 A 25 25 0 1 1 50 49" pathLength="100" className="rain-dial-fill" strokeDasharray={normalized * 100 + " 100"} />
        <circle cx="32" cy="32" r="18" className="rain-dial-face" />
        <line x1={32 + Math.sin(angle) * 8} x2={32 + Math.sin(angle) * 15} y1={32 - Math.cos(angle) * 8} y2={32 - Math.cos(angle) * 15} className="rain-dial-needle" />
      </svg>
    </div>
    <output>{text}</output>
  </div>;
}

export function RainCanvas({ density, intensity }: { density: number; intensity: number }) {
  const ref = useRef<HTMLCanvasElement>(null);
  const parameters = useRef({ density, intensity });
  useEffect(() => { parameters.current = { density, intensity }; }, [density, intensity]);
  useEffect(() => {
    const canvas = ref.current;
    const context = canvas?.getContext("2d");
    if (!canvas || !context) return;
    const motion = matchMedia("(prefers-reduced-motion: reduce)");
    const drops = Array.from({ length: 48 }, (_, index) => ({
      x: (index * 0.61803398875) % 1,
      phase: (index * 0.75487766625) % 1,
      passes: 3 + (index % 3),
      length: 7 + ((index * 7) % 9),
    }));
    const period = 12_000;
    let timer: number | undefined;
    let width = 0;
    let height = 0;
    const draw = () => {
      if (!width || !height || document.hidden) return;
      const { density: densityNow, intensity: intensityNow } = parameters.current;
      const phase = motion.matches ? 0.33 : (performance.now() % period) / period;
      context.clearRect(0, 0, width, height);
      context.strokeStyle = "rgba(99,172,205,0.28)";
      context.lineWidth = 1;
      context.beginPath();
      const count = Math.min(drops.length, Math.round(18 + width / 130 + densityNow * 15));
      for (let i = 0; i < count; i++) {
        const drop = drops[i];
        const length = drop.length + intensityNow * 3;
        const y = (drop.phase + phase * drop.passes) % 1 * (height + 44) - 22;
        const x = drop.x * width - y * .28;
        context.moveTo(x, y);
        context.lineTo(x - length * .28, y + length);
      }
      context.stroke();
    };
    const tick = () => {
      draw();
      if (!motion.matches && !document.hidden && width > 0 && height > 0) {
        timer = window.setTimeout(tick, 1000 / 24);
      }
    };
    const restart = () => { window.clearTimeout(timer); tick(); };
    const observer = new ResizeObserver(() => {
      width = canvas.clientWidth;
      height = canvas.clientHeight;
      canvas.width = Math.ceil(width * 0.75);
      canvas.height = Math.ceil(height * 0.75);
      context.setTransform(0.75, 0, 0, 0.75, 0, 0);
      restart();
    });
    observer.observe(canvas);
    motion.addEventListener("change", restart);
    document.addEventListener("visibilitychange", restart);
    return () => {
      document.removeEventListener("visibilitychange", restart);
      motion.removeEventListener("change", restart);
      window.clearTimeout(timer);
      observer.disconnect();
    };
  }, []);
  return <canvas className="rain-header-canvas" ref={ref} aria-hidden="true" />;
}
