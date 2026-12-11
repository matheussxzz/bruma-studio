import { setSlot, type Scene, type Slot } from "./rainScoreModel";
import type { ProjectState } from "./rainProjectState";

export type LibraryFile = { file: string; category: string };
type Role = "close" | "space" | "distant" | "thunder";
const roles: Record<Role, RegExp> = {
  close: /telhado|janela|barraca/i, space: /vento|natureza|floresta/i,
  distant: /floresta|natureza|chuva fraca|mar/i, thunder: /trovoadas|thunder/i,
};

export function searchAudioFolders(files: LibraryFile[], query: string, role: Role, limit = 3) {
  const tokens = query.toLowerCase().match(/\p{L}{4,}/gu) ?? [];
  if (!Object.hasOwn(roles, role)) return [];
  return files.filter(item => roles[role].test(item.category)).map(item => ({
    ...item, rank: tokens.filter(word => item.file.toLowerCase().includes(word)).length - (item.file.includes("(USADO)") ? 1 : 0),
  })).sort((a, b) => b.rank - a.rank || a.file.localeCompare(b.file))
    .slice(0, limit).map(({ file, category }) => ({ assetId: file, category }));
}

export function getProjectState(project: ProjectState, scene: Scene, index: number, revision: number, files: LibraryFile[], request: string) {
  const library = Object.fromEntries((Object.keys(roles) as Role[]).map(role => [role, searchAudioFolders(files, request, role)]));
  return {
    revision, activeAct: index,
    lockedPaths: project.locks.lockedPaths,
    durationSeconds: scene.duration_seconds,
    activeControls: scene.automation_keyframes[index],
    global: project.baseState.global,
    assets: project.assets,
    acts: scene.automation_keyframes.map(key => ({ startRatio: key.time_sec / scene.duration_seconds, intensity: key.rainfall.intensity })),
    thunder: scene.selected_assets?.rare_events?.[0]?.max_occurrences ?? 0,
    library,
  };
}

export function swapEnvironmentAsset(scene: Scene, slot: Role, assetId: string, files: LibraryFile[]): Scene {
  if (!Object.hasOwn(roles, slot) || !files.some(item => item.file === assetId && roles[slot].test(item.category))) return scene;
  return setSlot(scene, slot as Slot, assetId);
}

export function setTimelineActs(scene: Scene, starts: number[]): Scene {
  if (!Array.isArray(starts) || starts.length !== scene.automation_keyframes.length || starts[0] !== 0 ||
    starts.some((start, i) => !Number.isFinite(start) || start < 0 || start >= 1 || i > 0 && start <= starts[i - 1])) return scene;
  return {
    ...scene,
    automation_keyframes: scene.automation_keyframes.map((key, i) => ({ ...key, time_sec: starts[i] * scene.duration_seconds })),
  };
}
