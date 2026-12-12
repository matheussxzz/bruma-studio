import { useId, useLayoutEffect, useRef, useState, type PointerEvent, type ReactNode } from "react";

type Props = {
  children: ReactNode;
  laneHeight: number;
  baseLaneHeight: number;
  minLaneHeight: number;
  maxLaneHeight: number;
  trackCount: number;
  /** Fator de altura de cada camada (1 = altura geral). */
  laneWeights?: number[];
  trackColors: string[];
  rulerHeight: number;
  compact: boolean;
  expanded: boolean;
  onLaneHeight: (height: number | null) => void;
  onViewport: (metrics: { height: number; top: number }) => void;
};

type Drag = {
  pointer: number;
  mode: "scroll" | "top" | "bottom";
  y: number;
  scroll: number;
  railHeight: number;
  thumbTop: number;
  thumbHeight: number;
};

/** Menor alça que ainda dá para pegar pelas duas pontas e pelo meio. */
const MIN_THUMB = 36;

/**
 * Barra vertical como a do Adobe Audition: arrastar o meio rola as camadas; arrastar a
 * ponta de cima ou de baixo estica ou encolhe a alça, e o tamanho dela é a fração da
 * timeline que aparece na tela. Alça do tamanho da barra inteira mostra todas as camadas.
 * As cores ao fundo marcam onde fica cada camada.
 */
export function TimelineTrackScroll({
  children, laneHeight, baseLaneHeight, minLaneHeight, maxLaneHeight, trackCount, laneWeights, trackColors, rulerHeight,
  compact, expanded, onLaneHeight, onViewport,
}: Props) {
  const viewportId = useId();
  const viewport = useRef<HTMLDivElement>(null);
  const rail = useRef<HTMLDivElement>(null);
  const drag = useRef<Drag | null>(null);
  const anchor = useRef<{ scroll: number; height: number } | { top: number } | null>(null);
  const [metrics, setMetrics] = useState({ height: 0, total: 0, top: 0 });
  const [active, setActive] = useState<Drag["mode"] | null>(null);

  function readScroll() {
    const el = viewport.current;
    if (!el) return;
    const next = { height: el.clientHeight, total: el.scrollHeight, top: el.scrollTop };
    setMetrics(old => old.height === next.height && old.total === next.total && old.top === next.top ? old : next);
    onViewport(next);
  }

  useLayoutEffect(() => {
    // Observa também o conteúdo: a altura das camadas pode mudar depois deste efeito.
    const observer = new ResizeObserver(readScroll);
    const el = viewport.current;
    if (el) {
      observer.observe(el);
      for (const child of Array.from(el.children)) observer.observe(child);
    }
    return () => observer.disconnect();
  }, []);

  useLayoutEffect(() => {
    const el = viewport.current;
    if (el && anchor.current) {
      const origin = anchor.current;
      if ("top" in origin) el.scrollTop = origin.top;
      else el.scrollTop = origin.scroll <= rulerHeight ? origin.scroll
        : rulerHeight + (origin.scroll - rulerHeight) * laneHeight / origin.height;
      anchor.current = null;
    }
    readScroll();
    const frame = requestAnimationFrame(readScroll);
    return () => cancelAnimationFrame(frame);
  }, [laneHeight, trackCount, rulerHeight]);

  const weights = laneWeights ?? Array.from({ length: trackCount }, () => 1);
  const units = weights.reduce((sum, w) => sum + w, 0);
  const overflow = Math.max(0, metrics.total - metrics.height);
  const thumb = Math.min(metrics.height, Math.max(MIN_THUMB, metrics.height ** 2 / Math.max(1, metrics.total)));
  const thumbTop = overflow > 0 ? (metrics.top / overflow) * (metrics.height - thumb) : 0;
  const clampLane = (height: number) => Math.max(minLaneHeight, Math.min(maxLaneHeight, Math.round(height)));

  /** Altura de camada para que a parte visível seja `fraction` da timeline. */
  const laneForFraction = (fraction: number, viewHeight: number) =>
    clampLane((viewHeight / Math.max(0.01, fraction) - rulerHeight) / Math.max(1, units));

  function startDrag(event: PointerEvent<HTMLElement>, mode: Drag["mode"]) {
    if (event.button !== 0 || drag.current || !viewport.current || !rail.current) return;
    const railHeight = rail.current.clientHeight;
    if (!railHeight || (mode === "scroll" && overflow === 0)) return;
    event.preventDefault();
    event.stopPropagation();
    event.currentTarget.focus({ preventScroll: true });
    try { event.currentTarget.setPointerCapture(event.pointerId); } catch { /* ponteiro já solto */ }
    drag.current = {
      pointer: event.pointerId, mode, y: event.clientY, scroll: viewport.current.scrollTop,
      railHeight, thumbTop, thumbHeight: thumb,
    };
    setActive(mode);
  }

  function move(event: PointerEvent<HTMLElement>) {
    const origin = drag.current;
    const el = viewport.current;
    if (!origin || origin.pointer !== event.pointerId || !el) return;
    const dy = event.clientY - origin.y;
    const rh = origin.railHeight;
    if (origin.mode === "scroll") {
      const travel = rh - origin.thumbHeight;
      if (travel > 0) el.scrollTop = origin.scroll + dy * (el.scrollHeight - el.clientHeight) / travel;
      return;
    }
    // Uma ponta segue o mouse e a outra fica parada, como no Audition.
    const bottom = origin.thumbTop + origin.thumbHeight;
    const top = origin.mode === "top" ? Math.max(0, Math.min(bottom - MIN_THUMB, origin.thumbTop + dy)) : origin.thumbTop;
    const end = origin.mode === "bottom" ? Math.min(rh, Math.max(top + MIN_THUMB, bottom + dy)) : bottom;
    const fraction = (end - top) / rh;
    const next = laneForFraction(fraction, el.clientHeight);
    const total = rulerHeight + units * next;
    const scroll = Math.max(0, Math.min(total - el.clientHeight, (top / rh) * total));
    if (next === laneHeight) { el.scrollTop = scroll; return; }
    anchor.current = { top: scroll };
    onLaneHeight(next);
  }

  function stop(event: PointerEvent<HTMLElement>) {
    if (drag.current?.pointer === event.pointerId) {
      drag.current = null;
      setActive(null);
      // A altura final das camadas pode chegar um quadro depois; relê para a alça bater.
      requestAnimationFrame(() => requestAnimationFrame(readScroll));
    }
  }

  const fitAll = () => {
    const el = viewport.current;
    if (!el) return;
    anchor.current = { top: 0 };
    onLaneHeight(laneForFraction(1, el.clientHeight));
  };

  const content = rulerHeight + units * laneHeight;
  const before = (index: number) => weights.slice(0, index).reduce((sum, w) => sum + w, 0);
  const bands = trackColors.map((color, index) => {
    const from = ((rulerHeight + before(index) * laneHeight) / content) * 100;
    const to = ((rulerHeight + before(index + 1) * laneHeight) / content) * 100;
    return `${color} ${from}% calc(${to}% - 1px), transparent calc(${to}% - 1px) ${to}%`;
  });

  const handlers = {
    onPointerMove: move,
    onPointerUp: (event: PointerEvent<HTMLElement>) => { move(event); stop(event); },
    onPointerCancel: stop,
    onLostPointerCapture: stop,
  };

  return <div className="timeline-lanes" style={compact && !expanded ? {
    height: rulerHeight + (trackCount ? Math.max(2, trackCount) * baseLaneHeight : 0),
  } : undefined}>
    <div className="tracks-scroll" id={viewportId} ref={viewport} onScroll={readScroll}>
      {children}
    </div>
    {trackCount > 0 && <div className={"timeline-vertical-rail" + (active ? " is-dragging" : "")} ref={rail}
      onPointerDown={event => {
        if (event.target !== event.currentTarget || event.button !== 0 || !viewport.current) return;
        const y = event.clientY - event.currentTarget.getBoundingClientRect().top;
        viewport.current.scrollBy(0, y < thumbTop ? -metrics.height : metrics.height);
      }}>
      <div className="timeline-vertical-bands" aria-hidden="true"
        style={{ background: `linear-gradient(180deg, transparent 0 ${(rulerHeight / content) * 100}%, ${bands.join(", ")})` }} />
      <div className={"timeline-vertical-thumb" + (active ? ` is-${active}` : "")} style={{ top: thumbTop, height: thumb }}>
        <div className="timeline-vertical-edge timeline-vertical-edge-top" role="slider" tabIndex={-1}
          aria-label="Esticar a área visível pelo topo" title="Arraste para ampliar ou reduzir as camadas (duplo clique: ver todas)"
          onPointerDown={event => startDrag(event, "top")} onDoubleClick={fitAll} {...handlers}><span /></div>
        <div className="timeline-vertical-scroll-grip" role="scrollbar" tabIndex={overflow ? 0 : -1}
          aria-controls={viewportId} aria-label="Rolar faixas da timeline" aria-orientation="vertical"
          aria-valuemin={0} aria-valuemax={overflow} aria-valuenow={Math.round(metrics.top)}
          title="Arraste para rolar as camadas"
          onPointerDown={event => startDrag(event, "scroll")} {...handlers}
          onKeyDown={event => {
            const el = viewport.current;
            if (!el) return;
            switch (event.key) {
              case "ArrowUp": el.scrollBy(0, -laneHeight); break;
              case "ArrowDown": el.scrollBy(0, laneHeight); break;
              case "PageUp": el.scrollBy(0, -metrics.height); break;
              case "PageDown": el.scrollBy(0, metrics.height); break;
              case "Home": el.scrollTop = 0; break;
              case "End": el.scrollTop = overflow; break;
              default: return;
            }
            event.preventDefault();
          }} />
        <div className="timeline-vertical-edge timeline-vertical-edge-bottom" role="slider" tabIndex={-1}
          aria-label="Esticar a área visível pela base" title="Arraste para ampliar ou reduzir as camadas (duplo clique: ver todas)"
          onPointerDown={event => startDrag(event, "bottom")} onDoubleClick={fitAll} {...handlers}><span /></div>
      </div>
    </div>}
  </div>;
}
