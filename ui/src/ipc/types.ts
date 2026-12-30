// ============================================================================
// Audion Studio AI v3.0.0 — Contrato IPC (UI <-> Backend Tauri/Rust)
// FONTE DA VERDADE. Os structs Rust em engine/ e src-tauri/ espelham isto
// (serde, snake_case). Não altere nomes de campos sem alterar o backend.
// ============================================================================

export type Provider = "antigravity" | "claude-code";

export type SensationId =
  | "dormir_profundo"
  | "relaxar"
  | "acalmar"
  | "foco"
  | "meditar"
  | "tempestade";

export type IntensityLevel = "suave" | "equilibrada" | "intensa";

export interface Settings {
  vault_roots: string[];          // pastas VFX (somente leitura)
  data_dir: string;               // Documents\AudionStudio
  exports_dir: string;            // Documents\AudionStudio\Exports
  provider: Provider;
  cache_max_mb?: number;
  audio_output_device?: string | null; exclusive_preview?:boolean;
}

export interface CacheStats {
  proxy_bytes: number;
  peaks_bytes: number;
  total_bytes: number;
  proxy_count: number;
  max_bytes: number;
}

export interface AudioDeviceInfo {
  shared_min_us?: number | null;
  name: string;
  is_default: boolean;
  sample_rate: number;
  channels: number;
}

export interface CategoryStat {
  category: string;               // nome da subpasta de 1º nível (ex.: "janela", "trovoadas")
  count: number;
  total_duration_sec: number;
}

export interface ScanSummary {
  total_files: number;
  indexed: number;
  new_files: number;
  skipped: number;
  categories: CategoryStat[];
}

export interface ScanProgress {          // evento "scan-progress"
  done: number;
  total: number;
  current: string;
}

export interface ScenePlan {
  environment_mode: "outdoor" | "indoor" | "sheltered";
  included_elements: string[];
  excluded_elements: string[];
  suggested_sensation: SensationId;
  suggested_preset: string;
  suggested_occlusion_pct: number;
  suggested_reverb_mix: number;
  act_blueprint: string[];
  visual_cues: string[];
  acoustic_summary: string;
  warmth_score: number;
  brightness_score: number;
  forest_score: number;
}

export interface ProjectInfo {
  project_id: string;
  slug: string;
  title: string;
  bundle_path: string;
  image_path: string | null;      // cópia da imagem dentro do bundle (intake/frame.jpg|png)
  duration_sec: number;           // padrão 36000
  variation_group?: string;
  variation_number?: number;
  loop_tail_seconds?: number;
  /** Pasta escolhida no Diretor para o áudio exportado e as gravações usadas. */
  export_dir?: string;
  style_preset: string;
  uniqueness_seed: number;
  created_at: string;             // ISO
  description?: string;
  sensation?: SensationId;
  intensity?: IntensityLevel;
  scene_plan?: ScenePlan | null;
}

// ---------------- EDL (espelha config/edl.schema.json) ----------------------
/** `linear`: reta até o próximo ponto. Sem ele a curva é suave. */
export interface AutomationPoint { time_sec: number; gain_db: number; linear?: boolean; }
export interface PanPoint { time_sec: number; pan: number; linear?: boolean; }
export type FadeCurve = "equal_power" | "linear" | "s_curve" | "logarithmic";
/** O que a pessoa ajustou à mão no clipe. */
export interface ClipEdit {
  fade_in_sec?: number; fade_out_sec?: number; fade_in_curve?: number; fade_out_curve?: number;
  join_curve?: FadeCurve; join_sec?: number; pan_points?: PanPoint[];
}

export interface Segment {
  playback_trim?: { origin_id: string; offset_sec: number; duration_sec: number };
  edit?: ClipEdit;
  segment_id: string;
  source_clip_id: string;
  source_start_sec: number;
  source_end_sec: number;
  timeline_start_sec: number;
  timeline_end_sec: number;
  remix_mode: "Audition_Seamless_Remix" | "SubSlice_Shuffle" | "OneShot_Event" | "Direct" | "SourceLoop" | "Texture_Weave";
  sub_slice_range_sec?: [number, number];
  crossfade_ms: number;
  transition_in_crossfade_ms?: number;
  crossfade_curve?: FadeCurve;
  zero_crossing_snap_ms?: number;
  segment_seed?: number;
  slack_variation_pct?: number;
  micro_pitch_cents_range?: [number, number];
  micro_gain_db_range?: [number, number];
  perlin_intensity_mod?: boolean;
  automation_points?: AutomationPoint[];
  /** Etapa 3: trecho "casa" da gravação neste ato (a remontagem tira ~80% dos pedaços dele). */
  home_window_sec?: [number, number];
  /** Etapa 3: largura do estéreo neste ato (1 = original). */
  stereo_width?: number;
}

export interface DspChain {
  highpass_hz?: number;
  lowpass_hz?: number;
  anti_hiss_air_shelf_db?: number;
  de_harsh_band_hz?: number;
  de_harsh_cut_db?: number;
  downward_expander_enabled?: boolean;
  eq_3band?: { low_db?: number; mid_db?: number; high_db?: number; low_hz?: number; mid_hz?: number; high_hz?: number };
  // Efeitos Nativos v2.0.0 (Imersão Chuva & Natureza)
  reverb_mix?: number;                // 0.0..1.0
  reverb_room_size?: number;          // 0.0..1.0
  reverb_damping?: number;            // 0.0..1.0
  window_occlusion_pct?: number;      // 0..100 (simulador acústico de vidro/parede)
  stereo_width?: number;              // 0.0..2.0 (Mid-Side Imager)
  wind_autopan_hz?: number;           // 0.0..1.0 (LFO lento nas árvores)
  wind_autopan_depth?: number;        // 0.0..1.0
  tape_warmth_pct?: number;           // 0..100 (saturação analógica suave)
  de_clicker_enabled?: boolean;       // suaviza estalos abruptos
  // Controles de Bypass & Pre-Delay v3.0.0
  bypass_all?: boolean;
  eq_enabled?: boolean;
  occlusion_enabled?: boolean;
  reverb_enabled?: boolean;
  reverb_pre_delay_ms?: number;       // 0..60 ms
  stereo_enabled?: boolean;
  warmth_enabled?: boolean;
  autopan_enabled?: boolean;
  // Narrativa espacial & movimento lento v4.0.0
  pan_automation?: PanPoint[];
  distance_automation?: { time_sec: number; distance: number }[];
  tone_automation?: { time_sec: number; bands: [[number, number], [number, number], [number, number]] }[];
  distance_offset?: number;
  spatial_enabled?: boolean;
  slow_drift_enabled?: boolean;
  slow_drift_depth_db?: number;      // 0..4 dB
  slow_drift_seed?: number;
  thunder_distance_tone?: boolean;
  sleep_safe_thunder?: boolean;
  ir_preset?: string;
  user_locked?: string[];
  scene_automation?: { time_sec: number; occlusion_pct: number; width: number; distance: number }[];
}

export type TrackRole = "base_ambience" | "secondary_texture" | "event_drama" | "sub_room_tone";
export type ColorToken = "rain_blue" | "heavy_rain_indigo" | "wind_teal" | "thunder_amber" | "nature_sage";

export interface Track {
  id: string;
  name: string;
  role: TrackRole;
  color_token?: ColorToken;
  gain_db: number;
  pan: number;
  mute?: boolean;
  solo?: boolean;
  /** Respiração orgânica: o volume deriva até ±1,5 dB em ciclos de 6 a 18 min. */
  meander?: boolean;
  gain_automation?: AutomationPoint[];
  dsp_chain?: DspChain;
  segments: Segment[];
}

export interface ChapterMarker { time_sec: number; label: string; highlight_audition: boolean; }

export interface BinauralSleep { enabled: boolean; carrier_hz: number; beat_hz: number; level_db: number; duration_min: number; }

export interface Edl {
  schema_version: "1.0.0" | "3.0.0" | "4.0.0";
  project_id: string;
  uniqueness_seed: number;
  total_duration_sec: number;
  sample_rate: 44100 | 48000;
  target_lufs: number;
  true_peak_max_dbtp: number;
  cached_calibration_gain?: number | null;
  sensation?: SensationId;
  headphone_binaural?: boolean | null;
  headphone_bs2b?: boolean | null;
  acoustic_bed?: { kind: "pink" | "brown" | "warm_sub"; level_db: number } | null;
  binaural_sleep?: BinauralSleep | null;
  creative_brief?: CreativeBrief | null;
  tracks: Track[];
  chapter_markers: ChapterMarker[];
  /** Curva de volume da mixagem inteira. */
  master_automation?: AutomationPoint[] | null;
  /** Marcadores de trabalho: não viram capítulo. */
  user_markers?: ChapterMarker[];
}

export interface SpatialPath {
  layer: string;
  waypoints: [number, number, number][];
  story: string;
}

/** Decisões criativas de UM vídeo (v4): nada de template fixo. */
export interface CreativeBrief {
  seed: number;
  variation: number;
  spatial_paths: SpatialPath[];
  micro_event_kinds: string[];
  micro_events_per_hour: number;
  drift_depth_db: number;
  novelty_score: number;
  [key: string]: unknown;
}

export interface RepeatedExcerpt {
  segment_id: string;
  name: string;
  timeline_start_sec: number;
  source_start_sec: number;
  source_end_sec: number;
  pct: number;
  video_title: string;
}

export interface OriginalityReport {
  /** Só vem quando reprova. */
  repeated_excerpts?: RepeatedExcerpt[];
  creative_similarity?: number;
  max_source_reuse_pct: number;
  same_channel_max_reuse_pct?: number;
  same_channel_cumulative_reuse_pct?: number;
  global_cumulative_reuse_pct?: number;
  /** % que volta a gravações já usadas no próprio vídeo, e quais (nome, entradas). */
  internal_reuse_pct?: number;
  internal_repeats?: [string, number][];
  channel_cooldown_violations?: string[];
  /** Ausente: o acumulado no canal só avisa. */
  cumulative_limit_pct?: number | null;
  closest_video?: string | null;
  creative_distance: number;
  /** "aprovado" | "alerta" | "reprovado" | "sem_historico"; vazio em relatórios antigos. */
  verdict?: string;
  /** Impede a exportação sem confirmação. */
  blocks?: boolean;
  /** Quanto da chuva principal é gravação diferente, em % da duração. */
  base_distinct_pct?: number;
  base_recordings?: number;
  /** Quantas gravações faltam no acervo, por categoria. */
  base_missing?: [string, number][];
  compared_videos?: number | null;
  approved: boolean;
  notes: string[];
}

// ---------------- Chat / Relatório ------------------------------------------
export interface ChatMsg {
  ts: string;                     // ISO
  kind: "agent" | "user" | "system";
  agent_role: string;             // "diretor_criativo" | "curador" | "camada_base" | "camada_textura" | "camada_eventos" | "remix_engineer" | "auditor_qa" | "user" | "system"
  stage: string;                  // "ideation" | "curation" | "layers" | "remix" | "qa" | "report" | "chat"
  message: string;
  progress_pct?: number | null;
  preview_jump_sec?: number | null;
  diff_summary?: string | null;
}

export interface SliceLine { source: string; timeline: string; jump_to_sec: number; }

export interface LayerBreakdown {
  track_id: string;
  track_name: string;
  clip_id: string;
  filename: string;
  slices: SliceLine[];
  notes: string;
}

export interface QaBadge {
  integrated_lufs: number;
  true_peak_dbtp: number;
  noise_floor_dbfs: number;
  hiss_ratio_db: number;          // energia 8–16 kHz relativa a 500 Hz–2.5 kHz
  phase_correlation: number;
  seam_max_delta_db: number;
  failed_join_sec?:number;
  approved: boolean;
}

export interface Bookmark { label: string; time_sec: number; }

export interface ReportPayload {
  export_measurement?: {readings?:{format:string;integrated_lufs:number;true_peak_dbtp:number}[];integrated_lufs:number;true_peak_dbtp:number;target_lufs:number;duration_sec:number;measured_at:string;files:string[];acoustic_match?:[number,string]|null} | null;
  summary_md: string;
  layers_breakdown: LayerBreakdown[];
  qa_badge: QaBadge | null;
  audition_bookmarks: Bookmark[];
  originality?: OriginalityReport | null;
  creative_notes?: string[];
  narrative_check?: NarrativeCheck | null;
}

export interface NarrativeCheckItem { som: string; status: "ok" | "aproximada" | "parcial" | "ausente"; detail: string; }

export interface NarrativeCheck {
  layers_ok: number;
  layers_placed?: number;
  layers_total: number;
  items: NarrativeCheckItem[];
  missing_in_library: string[];
}

export interface ClipMeta {
  stereo?: [number[],number[]] | null;
  clip_id: string;
  filename: string;
  category: string;
  duration_sec: number;
  sample_rate: number;
  channels: number;
  peaks?: number[];               // waveform real normalizada (0..1)
}

export interface ProjectState {
  info: ProjectInfo;
  edl: Edl | null;
  edl_version: number;            // nº de snapshots em edl.history
  chat: ChatMsg[];
  report: ReportPayload | null;
  clips: Record<string, ClipMeta>; // metadados dos clip_ids usados na EDL
}

// ---------------- Audição / Render ------------------------------------------
export interface PreviewResult {
  path: string;                   // WAV temporário — tocar com convertFileSrc(path)
  start_sec: number;
  duration_sec: number;
  integrated_lufs: number;
  true_peak_dbtp: number;
}

export interface ExportOptions {
  wav: boolean;
  mp3: boolean;
  m4a: boolean;
  bit_depth: 16 | 24;
  sample_rate: 44100 | 48000;
  output_dir?: string | null;
  copy_sources?: boolean;
}

export interface ExportEstimate {
  wav_bytes: number;
  mp3_bytes: number;
  m4a_bytes: number;
  free_bytes: number;
  sources_count?: number;
  sources_bytes?: number;
  required_bytes: number;          // max(total*1.15, total+5GB)
  ok: boolean;
  output_dir: string;
}

export interface ExportProgress {   // evento "export-progress"
  stage: "calibrating" | "dual-sink" | "qa-verify" | "done" | "error";
  percent: number;                 // 0..100
  speed_x: number;                 // velocidade x tempo real
  eta_sec: number;
  message: string;
}

export interface ExportFile { path: string; format: "wav" | "mp3" | "m4a"; size_bytes: number; }

export interface ExportDone {       // evento "export-done"
  files: ExportFile[];
  integrated_lufs: number;
  true_peak_dbtp: number;
  elapsed_sec: number;
  chapters_txt_path?: string | null;
  chapters_text?: string | null;
}

export interface ImageAnalysis {
  visual_cues: string[];
  acoustic_summary: string;
  suggested_preset: string;
  suggested_reverb_mix: number;
  suggested_occlusion_pct: number;
  warmth_score: number;
  brightness_score: number;
  forest_score: number;
}

export interface NativePlaybackState {
  output_period_us?: number;
  seek_callback_us?: number;
  underrun_frames?: number;
  is_playing: boolean;
  position_sec: number;
  peak_l?: number;
  peak_r?: number;
  rms_l?: number;
  rms_r?: number;
  momentary_lufs?: number;
}

export interface TrackOverview {   // envelope 0..1 para desenhar a faixa no minimap/timeline
  track_id: string;
  points: number[];
}

export interface AiModel {
  id: string;
  label: string;
  runtime: "claude_cli" | "mcp_host" | string;
  note: string;
  vision?: boolean;
  provider?: string;
}

export interface AiAgentRole { role: string; label: string; model: string; provider?: string; }

export interface AiProvider { id: string; label: string; available: boolean; }

export interface AiModels {
  models: AiModel[];
  roles: AiAgentRole[];
  providers?: AiProvider[];
  claude_available: boolean;
}

export interface SoundDescription {
  text: string;
  act_starts?: number[];
  layer_map?: { duracao_total: string; posicao_ouvinte: string; curvas_chuva?: { density: number; intensity: number; wetness: number; distance: number }[]; nomes_atos?: string[]; camadas: { som: string; tipo: string; arquivo?: string; distancia?: string; frequencia_eventos?: string | null; trechos?:{de:string;ate:string;origem:string|string[]}[]; entrada?:{fade_min:number;precursor_antes_min?:number}; saida?:{fade_min:number}; inicio?: string; fim?: string; automacao?: {tempo:string; fade_min:number; volume_db:number}[] }[] };
  title?: string | null;
  source: "claude" | "codex" | "gemini" | "local" | string;
  model?: string | null;
  warning?: string | null;
}

/** O que o motor entende do texto antes de compor. */
export interface ScenePreview {
  /** Onde a chuva bate, como o motor leu (id de `SURFACES`). */
  surface: string | null;
  included: string[];
  excluded: string[];
  layer_map: Pick<NonNullable<SoundDescription["layer_map"]>, "camadas"> | null;
}

/** Diagnóstico rápido de uma gravação. Vazio = ela ainda não passou pela análise completa. */
export interface ClipDiagnosis {
  filename: string; lufs: number; air_db: number | null; hiss: boolean; clicks: boolean | null; clean_zone: [number, number] | null;
  channel: string; plays_in_channel: number;
}

export interface SurfaceRecording { clip_id: string; file: string; filename: string; category: string; duration_sec: number; used_in: number }

/** Uma ideia de camada nova, com a gravação do acervo que a toca. */
export interface LayerSuggestion {
  clip_id: string; filename: string; name: string; why: string; used_in: number;
  /** Vezes por hora; 0 é uma camada contínua. */
  per_hour: number;
  level_db: number; pan: number;
}

export interface AiStatus {
  provider: Provider;
  claude_available: boolean;
  antigravity_mcp_registered: boolean;
  claude_code_mcp_registered?: boolean;
  codex_mcp_registered?: boolean;
  mcp_binary_path: string;
  session_running: boolean;
}

export interface AiSessionStart {
  mode: "spawned" | "manual";      // manual = colar prompt no chat do Antigravity
  prompt: string;
}

// ---------------- v5.1: acervo local e pacotes ----------------
export interface LibraryStatus {
  roots: string[];
  cloud_roots: string[];
  local_default: string;
  local_exists: boolean;
  busy: boolean;
}
export interface LibraryProgress {
  stage: "copying" | "packing" | "importing" | string;
  done_files: number;
  total_files: number;
  done_bytes: number;
  total_bytes: number;
  current: string;
}
export interface LibraryDone { ok: boolean; message: string; }
