import { Icon } from "../apple/Icon";
import { SENSATIONS } from "./sensations";
import type { SensationId } from "../../ipc/types";
import { clamp, setSlot, type Scene } from "./rainScoreModel";

const shapes: Record<SensationId, { start: number; high: number; quiet: number; presence: number; pass: number }> = {
  dormir_profundo: { start: .21, high: .46, quiet: .32, presence: .29, pass: 10900 },
  relaxar: { start: .31, high: .55, quiet: .34, presence: .42, pass: 14500 },
  acalmar: { start: .24, high: .40, quiet: .30, presence: .35, pass: 12500 },
  foco: { start: .43, high: .54, quiet: .48, presence: .49, pass: 15200 },
  meditar: { start: .24, high: .38, quiet: .27, presence: .36, pass: 13300 },
  tempestade: { start: .52, high: .84, quiet: .50, presence: .49, pass: 17000 },
};

export function withSensation(scene: Scene, id: SensationId, thunderFile?: string): Scene {
  const preset = shapes[id];
  const meta = SENSATIONS.find(s => s.id === id)!;
  const values = [preset.start, preset.high, (preset.high + preset.quiet) / 2, preset.quiet];
  let next: Scene = {
    ...scene,
    target_lufs: Number(meta.targetLufs.replace("−", "-").split(" ")[0]),
    automation_keyframes: scene.automation_keyframes.map((act, index) => {
      const intensity = values[Math.min(index, values.length - 1)];
      return {
        ...act,
        rainfall: { ...act.rainfall, intensity, density: clamp(intensity * 1.08) },
        spectral: { ...act.spectral, presence: [act.spectral.presence[0], preset.presence] },
      };
    }),
  };
  if (next.engine === "hybrid" && next.hybrid?.master) {
    next = { ...next, hybrid: { ...next.hybrid, master: { ...next.hybrid.master, low_pass_hz: preset.pass } } };
  }
  if (id === "dormir_profundo" || id === "acalmar" || id === "meditar") {
    next = { ...next, selected_assets: { ...next.selected_assets, rare_events: [] } };
  }
  if (id === "tempestade" && thunderFile && !next.selected_assets?.rare_events?.length && next.engine === "hybrid") {
    next = setSlot(next, "thunder", thunderFile);
  }
  return next;
}

export function RainCreativeBrief({ sensation, notes, target, onChoose, onNotes, onDirector }: {
  sensation?: string; notes: string; target: number;
  onChoose: (id: SensationId) => void; onNotes: (text: string) => void; onDirector: () => void;
}) {
  return <section className="rain-home-card" aria-label="Sensação e direção">
    <div className="rain-panel-head"><h3>Sensação e direção</h3><span>Alvo {target} LUFS</span></div>
    <label className="rain-extra">Quer acrescentar algo?
      <input type="text" maxLength={320} value={notes} placeholder="Ex.: mais vento, sem trovões, chuva abafada…" onChange={event => onNotes(event.target.value)} />
    </label>
    <div className="rain-sensations">
      {SENSATIONS.map(item => <button type="button" aria-pressed={item.id === sensation} key={item.id} onClick={() => onChoose(item.id)}>
        <span><Icon name={item.icon} size={15} />{item.label}</span><small>{item.note}</small>
      </button>)}
    </div>
    <div className="rain-home-actions"><button type="button" onClick={onDirector}>Abrir Diretor de som</button></div>
  </section>;
}
