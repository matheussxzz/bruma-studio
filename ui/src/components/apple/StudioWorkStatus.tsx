import { useEffect, useRef, useState } from "react";
import type { createStudioWorkScene } from "./studioWorkScene";

export function StudioWorkStatus({ title, detail, waiting = false }: {
  title: string;
  detail?: string;
  waiting?: boolean;
}) {
  const surface = useRef<HTMLDivElement>(null);
  const scene = useRef<ReturnType<typeof createStudioWorkScene> | null>(null);
  const [rendered, setRendered] = useState(false);

  useEffect(() => {
    let closed = false;
    const host = surface.current;
    if (!host) return;
    void import("./studioWorkScene").then(({ createStudioWorkScene: create }) => {
      if (closed) return;
      scene.current = create(host, () => setRendered(false));
      setRendered(true);
    }).catch(() => {
      if (!closed) setRendered(false);
    });
    return () => {
      closed = true;
      scene.current?.dispose();
      scene.current = null;
    };
  }, []);

  useEffect(() => {
    if (rendered) scene.current?.setRunning(!waiting);
  }, [rendered, waiting]);

  return (
    <div className="studio-work" role="status" aria-live="polite">
      <div className="studio-work-copy"><strong>{title}</strong>{detail && <span>{detail}</span>}</div>
      <div className="studio-work-visual" aria-hidden="true">
        <div ref={surface} className="studio-work-canvas" style={{ visibility: rendered ? "visible" : "hidden" }} />
        {!rendered && <svg viewBox="0 0 96 72" width="76" height="57" className="studio-work-fallback">
          <path d="M23 31v-4a25 25 0 0 1 50 0v4" stroke="#68dff0" strokeWidth="4" fill="none" />
          <rect x="19" y="27" width="58" height="28" rx="10" fill="#17263a" stroke="#82dcea" strokeWidth="2" />
          <rect x="31" y="36" width="8" height="10" rx="4" fill="#75eaff" />
          <rect x="57" y="36" width="8" height="10" rx="4" fill="#75eaff" />
          <path d="M43 47q5 5 10 0M22 61h52" stroke="#a6edf8" strokeWidth="2" strokeLinecap="round" fill="none" />
        </svg>}
      </div>
    </div>
  );
}
