import { useSyncExternalStore } from "react";
import { actNames, defaultMaster, type Assets, type Key, type Scene } from "./rainScoreModel";

type Controls = Omit<Key, "time_sec">;
type Overrides = { [K in keyof Controls]?: Partial<Controls[K]> };
type Master = NonNullable<NonNullable<Scene["hybrid"]>["master"]>;
type Hybrid = NonNullable<Scene["hybrid"]>;
type AssetMap = Omit<Assets, "rare_events">;
type Rare = NonNullable<Assets["rare_events"]>[number];

export type ProjectState = {
  schemaVersion: "2.0";
  meta: {
    sceneName: string;
    videoTitle: string;
    soundNarrative: string;
    extraNotes?: string;
    sensation?: string;
    durationSeconds: number;
    loopTailSeconds?: number;
    seed?: number;
    sourceImagePath?: string;
    /** Prioridades opcionais só deste projeto (sons obrigatórios e pastas preferidas). */
    priorities?: import("./rainScoreModel").Priorities;
    /** Onde a chuva bate, escolhido ao criar (vazio: o motor lê do texto). */
    rainSurface?: string;
    engine: "hybrid" | "procedural";
  };
  locks: { lockedPaths: string[] };
  assets: AssetMap;
  baseState: Controls & {
    global: { highPassHz: number; lowPassHz: number; volumeDb: number; slopeDbOct: number; targetLufs: number; smartGainEnabled: boolean };
    spatial?: Pick<Hybrid, "close" | "space" | "distant" | "distant_spectral">;
  };
  timeline: {
    enabled: boolean;
    acts: { id: string; name: string; startRatio: number; endRatio: number; overrides: Overrides }[];
    rareEvents: (Omit<Rare, "window_seconds"> & { startRatio: number; endRatio: number })[];
    irChanges?: (Omit<NonNullable<Hybrid["ir_changes"]>[number], "at_seconds"> & { startRatio: number })[];
  };
};

type Json = null | boolean | number | string | Json[] | { [field: string]: Json | undefined };
export type Operation = { op: "set"; path: string[]; value: Json } | { op: "remove"; path: string[] };
type Source = "user" | "ai";
type Snapshot = { project: ProjectState; revision: number; canUndo: boolean; canRedo: boolean };
export const protectable = {
  "baseState.global.highPassHz": "High Pass",
  "baseState.global.lowPassHz": "Low Pass",
  "baseState.global.volumeDb": "Volume",
  "baseState.global.targetLufs": "Alvo LUFS",
  "baseState.global.smartGainEnabled": "Smart Gain",
  "assets.close_surface": "Gravação Close",
  "assets.space_acoustics": "Gravação Space e IR",
  "assets.distant_bed": "Gravação Distant",
  "timeline.rareEvents": "Trovões",
  "baseState.rainfall.density": "Densidade",
  "baseState.rainfall.intensity": "Intensidade",
  "baseState.rainfall.wetness": "Umidade",
  "baseState.rainfall.distance": "Distância",
  "baseState.spectral.mass": "Mass",
  "baseState.spectral.strength": "Strength",
  "baseState.spectral.presence": "Presence",
  "baseState.environment.drops": "Drops",
  "baseState.environment.blend": "Blend",
  "meta.videoTitle": "Título",
  "meta.soundNarrative": "Narrativa",
  "timeline.acts": "Posição e estrutura dos atos",
} as const;
export type LockPath = keyof typeof protectable;

function json<T>(value: T): T {
  return JSON.parse(JSON.stringify(value)) as T;
}

function differences<T extends object>(before: T, after: T, path: string[] = []): Operation[] {
  const result: Operation[] = [];
  for (const field of new Set([...Object.keys(before), ...Object.keys(after)])) {
    const a = (before as Record<string, unknown>)[field];
    const b = (after as Record<string, unknown>)[field];
    const next = [...path, field];
    if (Object.is(a, b)) continue;
    if (a && b && typeof a === "object" && typeof b === "object" &&
      (!Array.isArray(a) && !Array.isArray(b) || Array.isArray(a) && Array.isArray(b) && a.length === b.length)) {
      result.push(...differences(a, b, next));
    } else if (b === undefined) {
      result.push({ op: "remove", path: next });
    } else if (JSON.stringify(a) !== JSON.stringify(b)) {
      result.push({ op: "set", path: next, value: json(b) as Json });
    }
  }
  return result;
}

function keyOverrides(base: Controls, key: Controls, previous?: Overrides): Overrides {
  return Object.fromEntries((["rainfall", "spectral", "environment"] as const).flatMap(group => {
    const prior = previous?.[group] as Record<string, unknown> | undefined;
    const values = Object.fromEntries(Object.entries(key[group]).filter(([name, value]) => {
      if (prior && Object.hasOwn(prior, name) && JSON.stringify(value) === JSON.stringify(prior[name])) return true;
      return JSON.stringify(value) !== JSON.stringify((base[group] as Record<string, unknown>)[name]);
    }));
    return Object.keys(values).length ? [[group, values]] : [];
  }));
}

export function projectFromScene(scene: Scene, previous?: ProjectState): ProjectState {
  const key = scene.automation_keyframes[0];
  const base: Controls = previous ? {
    rainfall: previous.baseState.rainfall, spectral: previous.baseState.spectral, environment: previous.baseState.environment,
  } : { rainfall: key.rainfall, spectral: key.spectral, environment: key.environment };
  const master = scene.hybrid?.master ?? defaultMaster;
  const { rare_events, ...assets } = scene.selected_assets ?? {};
  const duration = scene.duration_seconds;
  const spatial = scene.hybrid && {
    close: scene.hybrid.close, space: scene.hybrid.space, distant: scene.hybrid.distant,
    distant_spectral: scene.hybrid.distant_spectral,
  };
  return json({
    schemaVersion: "2.0",
    meta: {
      ...previous?.meta, sceneName: previous?.meta.sceneName ?? scene.project_title, videoTitle: scene.project_title,
      soundNarrative: previous?.meta.soundNarrative ?? "", durationSeconds: duration,
      seed: scene.hybrid?.seed, engine: scene.engine ?? "procedural",
    },
    locks: previous?.locks ?? { lockedPaths: [] },
    assets,
    baseState: {
      ...base, spatial, global: {
        highPassHz: master.high_pass_hz, lowPassHz: master.low_pass_hz, slopeDbOct: master.slope_db_oct,
        volumeDb: master.volume_db, smartGainEnabled: !!scene.smart_gain, targetLufs: scene.target_lufs,
      },
    },
    timeline: {
      enabled: previous?.timeline.enabled ?? true,
      acts: previous?.timeline.enabled === false ? previous.timeline.acts : scene.automation_keyframes.map((entry, i, keys) => ({
        id: previous?.timeline.acts[i]?.id ?? "act_" + (i + 1),
        name: previous?.timeline.acts[i]?.name ?? actNames[i] ?? "Ato " + (i + 1),
        startRatio: entry.time_sec / duration,
        endRatio: keys[i + 1] ? keys[i + 1].time_sec / duration : 1,
        overrides: keyOverrides(base, entry, previous?.timeline.acts[i]?.overrides),
      })),
      rareEvents: (rare_events ?? []).map(({ window_seconds, ...event }) => ({
        ...event, startRatio: window_seconds[0] / duration, endRatio: window_seconds[1] / duration,
      })),
      irChanges: scene.hybrid?.ir_changes?.map(({ at_seconds, ...change }) => ({ ...change, startRatio: at_seconds / duration })),
    },
  });
}

export function sceneFromProject(project: ProjectState): Scene {
  const { meta, assets, baseState: base, timeline } = project;
  const duration = meta.durationSeconds;
  const master: Master = {
    high_pass_hz: base.global.highPassHz, low_pass_hz: base.global.lowPassHz,
    volume_db: base.global.volumeDb, slope_db_oct: base.global.slopeDbOct,
  };
  const acts: { startRatio: number; overrides: Overrides }[] =
    timeline.enabled ? timeline.acts : [{ startRatio: 0, overrides: {} }];
  return {
    project_title: meta.videoTitle, duration_seconds: duration, engine: meta.engine,
    target_lufs: base.global.targetLufs, smart_gain: base.global.smartGainEnabled,
    selected_assets: {
      ...assets, rare_events: timeline.rareEvents.map(({ startRatio, endRatio, ...event }) => ({
        ...event, window_seconds: [startRatio * duration, endRatio * duration],
      })),
    },
    hybrid: {
      ...base.spatial, master, seed: meta.seed,
      ir_changes: timeline.irChanges?.map(({ startRatio, ...change }) => ({ ...change, at_seconds: startRatio * duration })),
    },
    automation_keyframes: acts.map(({ startRatio, overrides }) => ({
      time_sec: startRatio * duration, rainfall: { ...base.rainfall, ...overrides.rainfall },
      spectral: { ...base.spectral, ...overrides.spectral }, environment: { ...base.environment, ...overrides.environment },
    })),
  };
}

function domain(path: string[]): string {
  if (path[0] === "timeline" && path[1] === "acts" && path[3] === "overrides") return ["baseState", ...path.slice(4)].join(".");
  return path.join(".");
}

function overlap(a: string, b: string) {
  return a === b || a.startsWith(b + ".") || b.startsWith(a + ".");
}

function blockedBy(project: ProjectState, path: string[]): string | undefined {
  const canonical = domain(path);
  // Whole-act replacement can also touch parameters inherited by that act.
  const wholeActs = path[0] === "timeline" && path[1] === "acts" && path.length <= 3;
  return project.locks.lockedPaths.find(locked =>
    overlap(locked, canonical) || wholeActs && /^baseState\.(rainfall|spectral|environment)\./.test(locked));
}

function unpackProtected(project: ProjectState, operations: Operation[]): Operation[] {
  return operations.flatMap(operation => {
    if (!blockedBy(project, operation.path)) return [operation];
    if (operation.op === "set" && operation.value && typeof operation.value === "object" && !Array.isArray(operation.value)) {
      return unpackProtected(project, Object.entries(operation.value).flatMap(([field, value]) =>
        value === undefined ? [] : [{ op: "set", path: [...operation.path, field], value }]));
    }
    return [operation];
  });
}

function applyOperation(root: ProjectState, operation: Operation) {
  const keys = operation.path;
  if (!keys.length || keys.some(key => ["__proto__", "prototype", "constructor"].includes(key))) throw new Error("Caminho de edição inválido.");
  let record = root as unknown as Record<string, unknown>;
  for (const key of keys.slice(0, -1)) {
    if (record[key] === undefined && operation.op === "set") record[key] = {};
    const value = record[key];
    if (!value || typeof value !== "object") throw new Error("O controle editado não existe nesta cena.");
    record = value as Record<string, unknown>;
  }
  const last = keys[keys.length - 1];
  if (operation.op === "remove") delete record[last];
  else record[last] = json(operation.value);
}

function freeze<T>(object: T): T {
  if (object && typeof object === "object" && !Object.isFrozen(object)) {
    Object.values(object).forEach(value => freeze(value));
    Object.freeze(object);
  }
  return object;
}

export class ProjectStateStore {
  private snapshot: Snapshot;
  private past: ProjectState[] = [];
  private future: ProjectState[] = [];
  private listeners = new Set<() => void>();
  private gesture = false;
  private grouped = false;

  constructor(scene: Scene) {
    this.snapshot = { project: freeze(projectFromScene(scene)), revision: 0, canUndo: false, canRedo: false };
  }

  getSnapshot = () => this.snapshot;
  subscribe = (callback: () => void) => {
    this.listeners.add(callback);
    return () => { this.listeners.delete(callback); };
  };

  private publish(project: ProjectState) {
    this.snapshot = {
      project: freeze(project), revision: this.snapshot.revision + 1,
      canUndo: this.past.length > 0, canRedo: this.future.length > 0,
    };
    this.listeners.forEach(callback => callback());
  }

  beginGesture() { this.gesture = true; this.grouped = false; }
  endGesture() { this.gesture = false; this.grouped = false; }

  dispatch(operations: Operation[], source: Source, revision = this.snapshot.revision) {
    if (revision !== this.snapshot.revision) return { changed: false, blocked: [], stale: true };
    const before = this.snapshot.project;
    const blocked: string[] = [];
    const allowed = (source === "ai" ? unpackProtected(before, operations) : operations).filter(operation => {
      if (source !== "ai") return true;
      if (operation.path[0] === "locks") { blocked.push("locks"); return false; }
      const lock = blockedBy(before, operation.path);
      if (lock) blocked.push(lock);
      return !lock;
    });
    if (!allowed.length) return { changed: false, blocked: [...new Set(blocked)], stale: false };
    const next = json(before);
    for (const operation of allowed) applyOperation(next, operation);
    if (!this.gesture || !this.grouped || source === "ai") {
      this.past = [...this.past.slice(-79), before];
      this.grouped = this.gesture && source === "user";
    }
    this.future = [];
    this.publish(next);
    return { changed: true, blocked: [...new Set(blocked)], stale: false };
  }

  editScene(scene: Scene, source: Source = "user", extras?: Partial<ProjectState["meta"]>) {
    const before = this.snapshot.project;
    const next = projectFromScene(scene, before);
    if (extras) next.meta = { ...next.meta, ...extras };
    return this.dispatch(differences(before, next), source);
  }

  replace(incoming: ProjectState) {
    return this.dispatch(differences(this.snapshot.project, incoming), "user");
  }

  toggleLock(path: LockPath) {
    const current = this.snapshot.project.locks.lockedPaths;
    const value = current.includes(path) ? current.filter(item => item !== path) : [...current, path];
    return this.dispatch([{ op: "set", path: ["locks", "lockedPaths"], value }], "user");
  }

  editBase(change: Partial<Controls>) {
    const before = this.snapshot.project;
    const next = { ...before, baseState: { ...before.baseState, ...change } };
    return this.dispatch(differences(before, next), "user");
  }

  undo() {
    const state = this.past.pop();
    if (!state) return;
    this.endGesture();
    this.future.push(this.snapshot.project);
    this.publish(state);
  }

  redo() {
    const state = this.future.pop();
    if (!state) return;
    this.endGesture();
    this.past.push(this.snapshot.project);
    this.publish(state);
  }
}

export function useProjectState(store: ProjectStateStore) {
  return useSyncExternalStore(store.subscribe, store.getSnapshot, store.getSnapshot);
}
