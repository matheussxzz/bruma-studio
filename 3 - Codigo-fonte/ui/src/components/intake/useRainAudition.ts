import { useCallback, useEffect, useRef, useState } from "react";
import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { clamp } from "./rainScoreModel";

export type RainSample = {
  path: string;
  engine: "procedural" | "hybrid";
  assets_used: { role: string; file: string; ir_db_before_normalization: number | null }[];
  peak_dbfs: [number, number];
  rms_dbfs: [number, number];
  start_seconds: number;
  duration_seconds: number;
  integrated_lufs: number;
  true_peak_dbtp: number;
};

type Playback = { audio: HTMLAudioElement; gain: GainNode; source: MediaElementAudioSourceNode };
type AudioGraph = { context: AudioContext; bus: GainNode; channels: [AnalyserNode, AnalyserNode] };

export function useRainAudition(json: string, start: number) {
  const [enabled, setEnabled] = useState(false);
  const [pending, setPending] = useState(false);
  const [error, setError] = useState("");
  const bars = useRef<HTMLOutputElement[]>([]);
  const scope = useRef<HTMLDivElement>(null);
  const graph = useRef<AudioGraph | undefined>(undefined);
  const playback = useRef<Playback | undefined>(undefined);
  const sequence = useRef(0);
  const work = useRef<Promise<unknown> | undefined>(undefined);

  function connect() {
    if (graph.current) return graph.current;
    const context = new AudioContext();
    const bus = context.createGain();
    const split = context.createChannelSplitter(2);
    const channels = [context.createAnalyser(), context.createAnalyser()] as const;
    bus.connect(context.destination);
    bus.connect(split);
    channels.forEach((channel, i) => { channel.fftSize = 1024; split.connect(channel, i); });
    graph.current = { context, bus, channels: [...channels] };
    return graph.current;
  }

  const stop = useCallback(() => {
    sequence.current++;
    setEnabled(false);
    setPending(false);
    const old = playback.current;
    playback.current = undefined;
    if (old) { old.audio.pause(); old.source.disconnect(); old.gain.disconnect(); }
  }, []);

  useEffect(() => () => {
    sequence.current++;
    playback.current?.audio.pause();
    void graph.current?.context.close().catch(() => {});
  }, []);

  useEffect(() => {
    if (!enabled) return;
    const id = ++sequence.current;
    const timeout = window.setTimeout(async () => {
      if (work.current) await work.current.catch(() => {});
      if (id !== sequence.current) return;
      setPending(true);
      setError("");
      try {
        const task = invoke<RainSample>("audition_rain_score", { json, start });
        work.current = task;
        const sample = await task;
        if (id !== sequence.current || !graph.current) return;
        const { context, bus } = graph.current;
        const audio = new Audio();
        audio.crossOrigin = "anonymous";
        audio.loop = true;
        audio.src = convertFileSrc(sample.path);
        const source = context.createMediaElementSource(audio);
        const gain = context.createGain();
        gain.gain.value = 0;
        source.connect(gain).connect(bus);
        try { await audio.play(); }
        catch (cause) { source.disconnect(); gain.disconnect(); throw cause; }
        if (id !== sequence.current) { audio.pause(); source.disconnect(); gain.disconnect(); return; }
        const old = playback.current;
        playback.current = { audio, source, gain };
        const time = context.currentTime;
        gain.gain.setValueAtTime(0, time);
        gain.gain.linearRampToValueAtTime(1, time + .12);
        if (old) {
          old.gain.gain.cancelScheduledValues(time);
          old.gain.gain.setValueAtTime(old.gain.gain.value, time);
          old.gain.gain.linearRampToValueAtTime(0, time + .12);
          window.setTimeout(() => { old.audio.pause(); old.source.disconnect(); old.gain.disconnect(); }, 150);
        }
      } catch (cause) {
        if (id === sequence.current) setError(String(cause));
      } finally {
        if (id === sequence.current) setPending(false);
      }
    }, 450);
    return () => { sequence.current++; clearTimeout(timeout); };
  }, [enabled, json, start]);

  useEffect(() => {
    let handle = 0;
    const buffers = [new Float32Array(1024), new Float32Array(1024)];
    const held = [0, 0];
    let last = 0;
    function animate(now: number) {
      const dt = Math.min(.1, (now - (last || now)) / 1000);
      last = now;
      const channels = graph.current?.channels;
      let total = 0;
      buffers.forEach((buffer, i) => {
        if (enabled && channels) channels[i].getFloatTimeDomainData(buffer);
        else buffer.fill(0);
        let peak = 0;
        let energy = 0;
        for (const value of buffer) { peak = Math.max(peak, Math.abs(value)); energy += value * value; }
        const rms = Math.sqrt(energy / buffer.length);
        total += rms;
        const normalized = (value: number) => clamp((20 * Math.log10(Math.max(value, 1e-6)) + 36) / 36);
        const p = normalized(peak);
        held[i] = Math.max(p, held[i] - dt * 20 / 36);
        const bar = bars.current[i];
        if (bar) {
          bar.style.setProperty("--level", (100 * normalized(rms)).toFixed(1) + "%");
          bar.style.setProperty("--peak", (100 * held[i]).toFixed(1) + "%");
        }
      });
      scope.current?.style.setProperty("--audio-glow", (clamp(total * 11) * 15).toFixed(1) + "px");
      if (enabled || held.some(Boolean)) handle = requestAnimationFrame(animate);
    }
    handle = requestAnimationFrame(animate);
    return () => cancelAnimationFrame(handle);
  }, [enabled]);

  function toggle() {
    if (enabled) { stop(); return; }
    try {
      void connect().context.resume().catch(cause => setError(String(cause)));
      setEnabled(true);
      setPending(true);
    } catch (cause) { setError(String(cause)); }
  }

  return { enabled, pending, error, bars, scope, toggle, stop };
}
