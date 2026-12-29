import type { BinauralSleep, Edl } from "../../ipc/types";
import { AppleSlider } from "../apple/AppleSlider";
import { AppleSwitch } from "../apple/AppleSwitch";

const SLEEP: BinauralSleep = { enabled: false, carrier_hz: 136.1, beat_hz: 2, level_db: -30, duration_min: 40 };
const db = (value: number) => `${value.toFixed(0).replace("-", "−")} dB`;
const row = { display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8, fontSize: 12 } as const;

/** Recursos de sono do vídeo inteiro: cama de ruído, modo fone e camada binaural. */
export function SleepPanel({ edl, onChange }: {
  edl: Edl; onChange: (patch: Partial<Edl>, commit: boolean) => void;
}) {
  const bed = edl.acoustic_bed;
  const sleep = { ...SLEEP, ...edl.binaural_sleep };
  const setSleep = (patch: Partial<BinauralSleep>, commit: boolean) => onChange({ binaural_sleep: { ...sleep, ...patch } }, commit);
  const sleepSlider = (label: string, key: "carrier_hz" | "beat_hz" | "level_db" | "duration_min", min: number, max: number, step: number, text: (value: number) => string) =>
    <AppleSlider label={label} min={min} max={max} step={step} value={sleep[key]} defaultValue={SLEEP[key]} formatValue={text}
      onChange={value => setSleep({ [key]: value }, false)} onCommit={value => setSleep({ [key]: value }, true)} />;
  return <div style={{ display: "grid", gap: 12 }}>
    <label style={row}>Cama de ruído
      <select value={bed?.kind ?? ""} onChange={event => {
        const kind = event.target.value as "" | NonNullable<typeof bed>["kind"];
        onChange({ acoustic_bed: kind ? { kind, level_db: bed?.level_db ?? -28 } : null }, true);
      }}>
        <option value="">Desligada</option>
        <option value="pink">Rosa</option>
        <option value="brown">Marrom</option>
        <option value="warm_sub">Grave quente (40–300 Hz)</option>
      </select>
    </label>
    {bed && <AppleSlider label="Volume da cama" min={-36} max={-16} step={1} value={bed.level_db} defaultValue={-28} formatValue={db}
      onChange={value => onChange({ acoustic_bed: { ...bed, level_db: value } }, false)}
      onCommit={value => onChange({ acoustic_bed: { ...bed, level_db: value } }, true)} />}
    <label style={row}>Modo fone
      <select value={!edl.headphone_binaural ? "" : edl.headphone_bs2b ? "bs2b" : "leve"}
        onChange={event => onChange({
          headphone_binaural: event.target.value ? true : null,
          headphone_bs2b: event.target.value === "bs2b" ? true : null,
        }, true)}>
        <option value="">Desligado</option>
        <option value="bs2b">Binaural (BS2B)</option>
        <option value="leve">Leve (antigo)</option>
      </select>
    </label>
    <div style={row}>Batida binaural
      <AppleSwitch compact ariaLabel="Ativar batida binaural" checked={sleep.enabled}
        onChange={enabled => setSleep({ enabled }, true)} />
    </div>
    <p className="rain-listen-note" style={{ margin: 0 }}>
      Efeito otimizado para fones de ouvido; mantém nível ultra-sutil para não incomodar em alto-falantes.
      Os estudos sobre ajudar a dormir têm resultados mistos.
    </p>
    {sleep.enabled && <>
      {sleepSlider("Volume da batida", "level_db", -36, -24, 1, db)}
      {sleepSlider("Batida", "beat_hz", .25, 4, .25, value => `${value.toFixed(2).replace(".", ",")} Hz`)}
      {sleepSlider("Tom", "carrier_hz", 110, 180, .1, value => `${value.toFixed(1).replace(".", ",")} Hz`)}
      {sleepSlider("Duração", "duration_min", 5, 45, 1, value => `${value} min`)}
    </>}
  </div>;
}
