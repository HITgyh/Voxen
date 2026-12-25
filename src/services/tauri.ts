import { invoke } from "@tauri-apps/api/core";
import { localizeBackendError } from "../i18n/errors";
import type { RecognitionLanguage } from "./recognitionLanguages";

export type ThemePreference = "system" | "dark" | "light";
export type AudioMode = "application" | "device" | "system";
export type BackendPreference = "auto" | "cuda" | "cpu";

export interface VadConfig {
  frameMs: number;
  threshold: number;
  minSpeechMs: number;
  endpointSilenceMs: number;
  preRollMs: number;
  postRollMs: number;
  maxSpeechMs: number;
}

export interface AudioSettings {
  mode: AudioMode;
  deviceId: string | null;
  deviceName: string | null;
  applicationId: string | null;
  applicationName: string | null;
  vad: VadConfig;
}

export interface ModelSettings {
  selection: string;
}

export interface InferenceSettings {
  backend: BackendPreference;
  deviceIndex: number;
}

export type SubtitleDisplayMode = "captions" | "transcript";
export type TranslationDisplayMode = "original" | "bilingual" | "translation";
export type SubtitleTextAlign = "left" | "center" | "right";
export type SubtitleVerticalAlign = "top" | "center" | "bottom";

export interface SubtitleSettings {
  hideAfterSeconds: number;
  fontFamily: string;
  fontSize: number;
  fontWeight: number;
  fontColor: string;
  textAlign: SubtitleTextAlign;
  lineHeight: number;
  backgroundColor: string;
  backgroundOpacity: number;
  windowOpacity: number;
  width: number;
  height: number;
  padding: number;
  borderRadius: number;
  verticalAlign: SubtitleVerticalAlign;
  maxLines: number;
  displayMode: SubtitleDisplayMode;
  showPrevious: boolean;
  alwaysOnTop: boolean;
  autoScroll: boolean;
  followLatest: boolean;
  clickThrough: boolean;
  overlayX: number | null;
  overlayY: number | null;
}

export interface StorageSettings {
  persistSessions: boolean;
  historyLimit: number;
}

export interface StartupSettings {
  startWithWindows: boolean;
  startMinimized: boolean;
  restoreOverlay: boolean;
}

export interface ShortcutSettings {
  startStop: string;
  toggleOverlay: string;
  showMain: string;
  toggleFollow: string;
}

export interface VocabularySettings {
  correctionEnabled: boolean;
}

export interface WindowSettings {
  mainX: number | null;
  mainY: number | null;
  mainWidth: number | null;
  mainHeight: number | null;
  quickX: number | null;
  quickY: number | null;
}

export interface OnboardingSettings {
  modelNoticeAccepted: boolean;
  acceptedModelIds: string[];
  modelNoticeAcceptedAtMs: number | null;
}

export type AppLanguage = "en-US" | "zh-CN";

export interface AppSettings {
  version: number;
  theme: ThemePreference;
  language: AppLanguage | string;
  /** ASR recognition language, independent from the interface locale. */
  recognitionLanguage: RecognitionLanguage | string;
  audio: AudioSettings;
  model: ModelSettings;
  inference: InferenceSettings;
  subtitle: SubtitleSettings;
  storage: StorageSettings;
  startup: StartupSettings;
  shortcuts: ShortcutSettings;
  vocabulary: VocabularySettings;
  window: WindowSettings;
  onboarding: OnboardingSettings;
  /** Optional local translation; disabled by default and independent of ASR. */
  translationEnabled: boolean;
  /** Original / Bilingual / Translation display while translation is enabled. */
  subtitleDisplayMode: TranslationDisplayMode;
}

export interface AppInfo {
  name: string;
  version: string;
  tagline: string;
  phase: string;
  platform: string;
  configDir: string;
  dataDir: string;
  modelsDir: string;
  databasePath: string;
}

export interface CpuInfo {
  brand: string;
  physicalCores: number;
  logicalCores: number;
}

export interface GpuInfo {
  name: string;
  memoryBytes: number;
  driverVersion: string;
  computeCapability: string | null;
}

export interface EnvironmentInfo {
  os: string;
  osVersion: string;
  cpu: CpuInfo;
  totalMemoryBytes: number;
  gpus: GpuInfo[];
  cudaDeviceDetected: boolean;
  backendCandidates: string[];
  probedAtMs: number;
  notes: string[];
}

export interface BackendStatus {
  preference: BackendPreference;
  effective: string;
  cudaAvailable: boolean;
  gpuName: string | null;
  engineReady: boolean;
  engineNote: string;
}

export interface StorageInfo {
  databasePath: string;
  fileSizeBytes: number;
  journalMode: string;
  sqliteVersion: string;
  schemaVersion: number;
  sessionCount: number;
  segmentCount: number;
  wordCount: number;
  ftsEnabled: boolean;
}

export type SessionStatus =
  | "created"
  | "recording"
  | "stopping"
  | "completed"
  | "interrupted"
  | "failed";

export interface SessionSummary {
  id: string;
  title: string;
  description: string | null;
  tags: string[];
  sourceMicrophone?: string | null;
  sourceApplication: string | null;
  sourceProcessId: number | null;
  sourceExecutable: string | null;
  startedAt: number;
  endedAt: number | null;
  durationMs: number | null;
  modelId: string | null;
  recognitionLanguage: string | null;
  engineId: string | null;
  status: SessionStatus;
  segmentCount: number;
  wordCount: number;
  preview: string;
  createdAt: number;
  updatedAt: number;
}

export interface ModelSource {
  label: string;
  url: string;
}

export type ModelInstallState = "installed" | "missing" | "size_mismatch" | "corrupt";
export type ModelKind = "asr" | "translation";

export interface ModelFileInfo {
  filename: string;
  sizeBytes: number;
  sha256: string;
}

export interface ModelInfo {
  id: string;
  name: string;
  role: string;
  architecture: string;
  quantization: string;
  runtime: string;
  languages: string[];
  streaming: boolean;
  license: string;
  licenseUrl: string;
  sizeBytes: number;
  sha256: string;
  filename: string;
  sources: ModelSource[];
  notes: string;
  kind: ModelKind;
  files: ModelFileInfo[];
  installed: boolean;
  status: ModelInstallState;
  path: string | null;
  actualSizeBytes: number | null;
  inferenceSupported: boolean;
  compatibilityNote: string;
}

export interface ModelsResponse {
  defaultModelId: string;
  modelsDir: string;
  models: ModelInfo[];
}

export interface AppError {
  code: string;
  message: string;
}

export function toAppError(error: unknown): AppError {
  if (typeof error === "object" && error !== null) {
    const record = error as Record<string, unknown>;
    if (typeof record.message === "string") {
      const code = typeof record.code === "string" ? record.code : "backend_error";
      return {
        code,
        message: localizeBackendError(code, record.message),
      };
    }
  }
  if (typeof error === "string") {
    return { code: "backend_error", message: localizeBackendError("backend_error", error) };
  }
  return { code: "unknown_error", message: localizeBackendError("unknown_error") };
}

export const getAppInfo = () => invoke<AppInfo>("get_app_info");
export const getEnvironment = () => invoke<EnvironmentInfo>("get_environment");
export const getBackendStatus = () => invoke<BackendStatus>("get_backend_status");
export const getSettings = () => invoke<AppSettings>("get_settings");
// Serialize writes across same-origin WebViews. Live controls merge only the
// requested fields into the latest snapshot, including changes from the tray.
export const patchLiveSettings = (patch: Partial<AppSettings>) =>
  navigator.locks.request("voxen.settings", async () => {
    const current = await getSettings();
    return invoke<AppSettings>("save_settings", {settings: {...current, ...patch}});
  });
export const resetSettings = () => invoke<AppSettings>("reset_settings");
export const openDataDirectory = () => invoke<void>("open_data_directory");
export const getStorageInfo = () => invoke<StorageInfo>("get_storage_info");
export const listSessions = (limit = 100) =>
  invoke<SessionSummary[]>("list_sessions", { limit });
export const listModels = () => invoke<ModelsResponse>("list_models");

// ---------- Phase 2: Native ASR engine, model download, transcript events ----------

export type AsrState =
  | "unloaded"
  | "loading_runtime"
  | "loading_model"
  | "ready"
  | "streaming"
  | "stopping"
  | "error";

export interface RuntimeInfo {
  found: boolean;
  rootDir: string | null;
  binDir: string | null;
  dllPath: string | null;
  source: string | null;
  searched: string[];
  requiredDllsPresent: boolean;
  missingDlls: string[];
  cudaRuntimeAvailable: boolean;
  missingCudaDlls: string[];
  notes: string[];
}

export interface AsrErrorInfo {
  code: string;
  message: string;
  atMs: number;
}

export interface AsrStatus {
  state: AsrState;
  runtime: RuntimeInfo;
  runtimeLoaded: boolean;
  runtimeVersion: string | null;
  runtimePath: string | null;
  gpuDetected: boolean;
  cudaRuntimeAvailable: boolean;
  cudaInitialized: boolean;
  engineLoaded: boolean;
  modelReady: boolean;
  modelId: string | null;
  activeBackend: string | null;
  backendPreference: BackendPreference;
  loadTimeMs: number | null;
  activeSessionId: string | null;
  lastError: AsrErrorInfo | null;
  engineNote: string | null;
  updatedAtMs: number;
}

export interface TranscriptWord {
  text: string;
  startMs: number;
  endMs: number;
  confidence: number | null;
}

export interface TranscriptEvent {
  seq: number;
  sessionId: string;
  streamId: string;
  segmentId: string;
  segmentIndex: number;
  revision: number;
  isFinal: boolean;
  text: string;
  startMs: number;
  endMs: number;
  words: TranscriptWord[] | null;
  confidence: number | null;
  engine: string;
  modelId: string;
  recognitionLanguage: string | null;
  source: string;
  emittedAtMs: number;
}

export interface AsrMetrics {
  sessionId: string;
  streamId: string;
  modelId: string;
  engine: string;
  activeBackend: string;
  runtimeVersion: string | null;
  realtimePaced: boolean;
  audioDurationMs: number;
  processedAudioMs: number;
  runtimeLoadMs: number | null;
  modelVerifyMs: number | null;
  modelLoadMs: number | null;
  streamOpenMs: number | null;
  wallTimeMs: number;
  computeMs: number;
  rtf: number;
  wallRtf: number;
  firstTextLatencyMs: number | null;
  firstTextComputeMs: number | null;
  finalizationLatencyMs: number | null;
  partialEvents: number;
  finalEvents: number;
  processRssMb: number | null;
  gpuMemoryUsedMb: number | null;
  cancelled: boolean;
  startedAtMs: number;
  finishedAtMs: number;
}

export interface WavTestStarted {
  sessionId: string;
  streamId: string;
  wavPath: string;
  audioDurationMs: number;
  realtimePaced: boolean;
  modelId: string;
  activeBackend: string | null;
}

export type DownloadPhase =
  | "downloading"
  | "verifying"
  | "installing"
  | "installed"
  | "cancelled"
  | "failed";

export interface ModelDownloadEvent {
  modelId: string;
  phase: DownloadPhase;
  downloadedBytes: number;
  totalBytes: number | null;
  percent: number | null;
  bytesPerSecond: number | null;
  sourceLabel: string | null;
  message: string;
  errorCode: string | null;
  atMs: number;
}

export interface ModelVerification {
  valid: boolean;
  expectedSizeBytes: number;
  actualSizeBytes: number | null;
  expectedSha256: string;
  actualSha256: string | null;
  message: string;
}

export const getAsrStatus = () => invoke<AsrStatus>("get_asr_status");
export const loadAsrModel = (modelId?: string) =>
  invoke<AsrStatus>("load_asr_model", { modelId: modelId ?? null });
export const unloadAsrModel = () => invoke<AsrStatus>("unload_asr_model");
export const startTestTranscription = (wavPath: string, realtimePaced = true) =>
  invoke<WavTestStarted>("start_test_transcription", { wavPath, realtimePaced });
export const stopTranscription = () => invoke<boolean>("stop_transcription");
export const pickWavFile = () => invoke<string | null>("pick_wav_file");

export const acceptModelLicense = (modelId: string) =>
  invoke<AppSettings>("accept_model_license", { modelId });
export const downloadModel = (modelId: string) =>
  invoke<ModelDownloadEvent>("download_model", { modelId });
export const cancelModelDownload = (modelId?: string) =>
  invoke<boolean>("cancel_model_download", { modelId: modelId ?? null });
export const getModelDownloadStatus = (modelId: string) =>
  invoke<ModelDownloadEvent | null>("get_model_download_status", { modelId });
export const verifyModel = (modelId: string) =>
  invoke<ModelVerification>("verify_model", { modelId });
export const removeModel = (modelId: string) =>
  invoke<ModelsResponse>("remove_model", { modelId });
export const openModelLicense = (modelId: string) =>
  invoke<void>("open_model_license", { modelId });


// ---------- Phase 3: Windows application audio capture & live pipeline ----------

export interface AudioFormatInfo {
  sampleRate: number;
  channels: number;
  sampleFormat: "pcm16" | "float32";
}

export interface CaptureErrorInfo {
  code: string;
  message: string;
  userAction: string | null;
  notifyUser: boolean;
  recoverable: boolean;
  atMs: number;
}

export interface ApplicationSource {
  applicationId: string;
  processId: number;
  processName: string;
  executablePath: string | null;
  processCreatedAtMs: number | null;
  displayName: string;
  sessionState: "active" | "inactive" | string;
  isAudioActive: boolean;
  sessionCount: number;
  captureSupported: boolean;
  captureSupportReason: string | null;
  captureScope: string;
  sessionDisplayName: string | null;
}

export interface CaptureSourcesResponse {
  sources: ApplicationSource[];
  defaultEndpointId: string | null;
  platformSupported: boolean;
  enumeratedAtMs: number;
  notes: string[];
}

export type CaptureState =
  | "idle"
  | "starting"
  | "capturing"
  | "stopping"
  | "error"
  | "device_changed"
  | "reconnecting"
  | "resuming"
  | "reconnected"
  | "reconnect_failed"
  | "target_process_exited";

export interface CaptureRecoveryDiagnostics {
  previousEndpointId: string | null;
  newEndpointId: string | null;
  notificationTimestampMs: number | null;
  attemptCount: number;
  maxAttempts: number;
  reconnectStartedAtMs: number | null;
  reconnectDurationMs: number | null;
  selectedProcessIdentity: string | null;
  audioFormatBefore: AudioFormatInfo | null;
  audioFormatAfter: AudioFormatInfo | null;
  activationResult: string | null;
  firstPacketAfterRecoveryMs: number | null;
  firstNonsilentPacketAfterRecoveryMs: number | null;
  audioGapMs: number;
  gapFrames: number;
  droppedFrames: number;
  asrState: string | null;
  sessionId: string | null;
  lastNotification: string | null;
  rebuildRequired: boolean | null;
  endpointChangeObservedCaptureContinued: boolean;
  notificationMode: string | null;
}

export interface Microphone { powerEpoch: number; id: string; name: string; available: boolean; isDefault: boolean }
export const listMicrophones = () => invoke<Microphone[]>("list_microphones");
export const startMicrophone = (device: Microphone, testOnly: boolean) =>
  invoke<CaptureSnapshot>("start_microphone", { deviceId: device.id, powerEpoch: device.powerEpoch, testOnly, confirmed: true });

export interface CaptureStatus {
  microphone?: Microphone | null;
  state: CaptureState;
  sessionId: string | null;
  streamId: string | null;
  application: ApplicationSource | null;
  scope: string;
  backend: string;
  captureFormat: AudioFormatInfo;
  systemMixFormat: AudioFormatInfo | null;
  systemMixFormatNote: string | null;
  startedAtMs: number | null;
  finishedAtMs: number | null;
  stopReason: string | null;
  lastError: CaptureErrorInfo | null;
  recovery: CaptureRecoveryDiagnostics | null;
  updatedAtMs: number;
}

export interface VadStatus {
  modelLoaded: boolean;
  modelPath: string | null;
  frameMs: number;
  threshold: number;
  minSpeechMs: number;
  endpointSilenceMs: number;
  preRollMs: number;
  postRollMs: number;
  maxSpeechMs: number;
  speechProbability: number;
  speechActive: boolean;
  speechOnsetMs: number | null;
  framesProcessed: number;
  speechFrames: number;
  utterancesStarted: number;
  utterancesEnded: number;
  discardedCandidates: number;
  maxLengthCuts: number;
  currentUtteranceMs: number;
  lastSpeechStartMs: number | null;
  lastSpeechEndMs: number | null;
  lastUtteranceDurationMs: number | null;
  lastEndReason: string | null;
  inferenceFrames: number;
  inferenceTotalMs: number;
  inferenceAvgMs: number;
  lastError: string | null;
}

export interface CaptureMetrics {
  streamId: string | null;
  sessionId: string | null;
  capturedFrames: number;
  capturedDurationMs: number;
  processedSamples: number;
  processedDurationMs: number;
  ringCapacityFrames: number;
  bufferedFrames: number;
  backlogMs: number;
  peakBufferedFrames: number;
  droppedFrames: number;
  droppedMs: number;
  overflowEvents: number;
  droppedPackets: number;
  contentionDrops: number;
  packetsPushed: number;
  packetsPopped: number;
  silentPackets: number;
  discontinuityPackets: number;
  sequenceGaps: number;
  gapFrames: number;
  lastSequence: number;
  vadModelResets: number;
  captureToProcessMsAvg: number;
  captureToProcessMsMax: number;
  rmsLevel: number;
  peakLevel: number;
  asrQueueCapacity: number;
  asrQueueDepth: number;
  asrQueueDroppedChunks: number;
  vad: VadStatus;
  updatedAtMs: number;
}

export interface CaptureSnapshot {
  status: CaptureStatus;
  metrics: CaptureMetrics;
}

export interface LiveAsrMetrics {
  sessionId: string;
  utteranceIndex: number;
  modelId: string;
  activeBackend: string;
  runtimeVersion: string | null;
  reason: string;
  partialEvents: number;
  finalEvents: number;
  audioMs: number;
  computeMs: number;
  rtf: number;
  streamOpenMs: number | null;
  firstTextLatencyMs: number | null;
  firstTextComputeMs: number | null;
  finalizationLatencyMs: number | null;
  totalUtterances: number;
  totalPartialEvents: number;
  totalFinalEvents: number;
  totalAudioMs: number;
  totalComputeMs: number;
  totalRtf: number;
  atMs: number;
}

export const listCaptureSources = () =>
  invoke<CaptureSourcesResponse>("list_capture_sources");
export const getCaptureStatus = () => invoke<CaptureSnapshot>("get_capture_status");
export const startCapture = (applicationId: string) =>
  invoke<CaptureSnapshot>("start_capture", { applicationId });
export const stopCapture = () => invoke<boolean>("stop_capture");


// ---------- Phase 4: persistence, history, transcript viewer & export ----------

export type HistorySort = "newest" | "oldest" | "duration_desc" | "duration_asc";

export interface HistoryQuery {
  search?: string | null;
  application?: string | null;
  tag?: string | null;
  model?: string | null;
  dateFromMs?: number | null;
  dateToMs?: number | null;
  sort?: HistorySort;
  limit?: number;
  offset?: number;
}

export interface HistoryPageResult {
  sessions: SessionSummary[];
  total: number;
  limit: number;
  offset: number;
  applications: string[];
  tags: string[];
  models: string[];
  searchEngine: "fts5" | "like" | string;
}

export interface SessionDetail {
  session: SessionSummary;
  segments: TranscriptSegmentDetail[];
}

export interface TranscriptWordDetail {
  id: string;
  wordIndex: number;
  text: string;
  startMs: number;
  endMs: number;
  confidence: number | null;
}

export interface TranscriptSegmentDetail {
  id: string;
  segmentIndex: number;
  /** Effective text selected by the backend (edited, corrected, or original). */
  text: string;
  startMs: number;
  endMs: number;
  createdAt: number;
  rawText: string;
  correctedText: string | null;
  editedText: string | null;
  isEdited: boolean;
  textSource: "original" | "corrected" | "edited" | string;
  translatedText: string | null;
  words: TranscriptWordDetail[];
}

export interface SessionEvent {
  sessionId: string;
  title: string;
  status: SessionStatus;
  startedAt: number;
  endedAt: number | null;
  durationMs: number | null;
  segmentCount: number;
  wordCount: number;
  sourceMicrophone?: string | null;
  sourceApplication: string | null;
  sourceProcessId: number | null;
  sourceExecutable: string | null;
  modelId: string | null;
  recognitionLanguage: string | null;
  engineId: string | null;
  saving: boolean;
  persistenceError: string | null;
  updatedAt: number;
}

export type ExportFormat = "txt" | "srt" | "vtt" | "json";

export interface ExportReceipt {
  path: string;
  format: ExportFormat;
  bytesWritten: number;
}

export const listHistorySessions = (query: HistoryQuery = {}) =>
  invoke<HistoryPageResult>("list_history_sessions", { query });
export const getSessionDetail = (sessionId: string) =>
  invoke<SessionDetail>("get_session_detail", { sessionId });
export const deleteSession = (sessionId: string) =>
  invoke<boolean>("delete_session", { sessionId });
export const exportSession = (
  sessionId: string,
  format: ExportFormat,
  includeMetadata = true,
  includeTimestamps = true,
  useOriginal = false,
  content: TranslationDisplayMode = "original",
) =>
  invoke<ExportReceipt | null>("export_session", {
    sessionId,
    format,
    includeMetadata,
    content,
    includeTimestamps,
    useOriginal,
  });
export const getActiveSession = () => invoke<SessionEvent | null>("get_active_session");

export const copyToClipboard = (text: string) =>
  invoke<void>("copy_to_clipboard", { text });
export const updateSessionDetails = (
  sessionId: string,
  title: string,
  description: string | null,
) =>
  invoke<SessionDetail>("update_session_details", {
    sessionId,
    title,
    description,
  });
export const addSessionTag = (sessionId: string, tag: string) =>
  invoke<SessionDetail>("add_session_tag", { sessionId, tag });
export const removeSessionTag = (sessionId: string, tag: string) =>
  invoke<SessionDetail>("remove_session_tag", { sessionId, tag });
export const setSegmentEditedText = (segmentId: string, editedText: string | null) =>
  invoke<SessionDetail>("set_segment_edited_text", { segmentId, editedText });


// ---------- Phase 5: floating subtitle overlay ----------

export interface OverlayState {
  visible: boolean;
  clickThrough: boolean;
  effectiveClickThrough: boolean;
  editing: boolean;
  alwaysOnTop: boolean;
  displayMode: SubtitleDisplayMode;
  width: number;
  height: number;
  x: number | null;
  y: number | null;
}

export interface SubtitlePatch {
  hideAfterSeconds?: number;
  fontFamily?: string;
  fontSize?: number;
  fontWeight?: number;
  fontColor?: string;
  textAlign?: SubtitleTextAlign;
  lineHeight?: number;
  backgroundColor?: string;
  backgroundOpacity?: number;
  windowOpacity?: number;
  width?: number;
  height?: number;
  padding?: number;
  borderRadius?: number;
  verticalAlign?: SubtitleVerticalAlign;
  maxLines?: number;
  displayMode?: SubtitleDisplayMode;
  showPrevious?: boolean;
  alwaysOnTop?: boolean;
  autoScroll?: boolean;
  followLatest?: boolean;
  clickThrough?: boolean;
}

export interface ExitRequestedPayload {
  activeSession: boolean;
}

export const getOverlayState = () => invoke<OverlayState>("get_overlay_state");
export const showOverlay = () => invoke<OverlayState>("show_overlay");
export const hideOverlay = () => invoke<OverlayState>("hide_overlay");
export const updateOverlayPreferences = (patch: SubtitlePatch) =>
  invoke<OverlayState>("update_overlay_preferences", { patch });
export const setOverlayEditing = (editing: boolean) =>
  invoke<OverlayState>("set_overlay_editing", { editing });
export const resetOverlayPosition = () => invoke<OverlayState>("reset_overlay_position");
export const showMainWindow = () => invoke<void>("show_main_window");
export const openOverlaySettings = () => invoke<void>("open_overlay_settings");
export const requestExit = () => invoke<void>("request_exit");
export const exitApplication = (stopSession: boolean) =>
  invoke<void>("exit_application", { stopSession });


// ---------- Phase 6: tray actions, shortcuts, startup, vocabulary, session workflow ----------

export interface AppNotice {
  tone: "info" | "good" | "danger" | string;
  message: string;
}

export type ShortcutAction = "startStop" | "toggleOverlay" | "showMain" | "toggleFollow";

export interface ShortcutStatus {
  action: ShortcutAction;
  label: string;
  shortcut: string;
  enabled: boolean;
  registered: boolean;
  error: string | null;
}

export interface ShortcutStatusResponse {
  shortcuts: ShortcutStatus[];
  backend: string;
}

export interface StartupStatus {
  registered: boolean;
  matchesCurrentExecutable: boolean;
  executablePath: string;
  registeredCommand: string | null;
  valueName: string;
  registryPath: string;
}

export type VocabularyCategory =
  | "artificial_intelligence"
  | "computer_science"
  | "mathematics"
  | "physics"
  | "chemistry"
  | "general_academic";

export interface VocabularyEntry {
  id: string;
  term: string;
  category: VocabularyCategory;
  enabled: boolean;
  createdAt: number;
  updatedAt: number;
}

export interface VocabularyInput {
  term: string;
  category: VocabularyCategory;
  enabled: boolean;
}

export interface VocabularyQuery {
  search?: string | null;
  category?: VocabularyCategory | null;
  enabled?: boolean | null;
}

export interface VocabularyCategoryInfo {
  id: VocabularyCategory;
  label: string;
  count: number;
}

export interface VocabularyListResult {
  entries: VocabularyEntry[];
  total: number;
  categories: VocabularyCategoryInfo[];
}

export interface VocabularyImportSummary {
  added: number;
  updated: number;
  skipped: number;
  total: number;
  warnings: string[];
}

export interface VocabularyExportReceipt {
  path: string;
  format: string;
  bytesWritten: number;
  count: number;
}

export const getStartupStatus = () => invoke<StartupStatus>("get_startup_status");
export const setStartWithWindows = (enabled: boolean) =>
  invoke<StartupStatus>("set_start_with_windows", { enabled });
export const getShortcutStatus = () =>
  invoke<ShortcutStatusResponse>("get_shortcut_status");

export const listVocabulary = (query: VocabularyQuery = {}) =>
  invoke<VocabularyListResult>("list_vocabulary", { query });
export const createVocabularyEntry = (input: VocabularyInput) =>
  invoke<VocabularyEntry>("create_vocabulary_entry", { input });
export const updateVocabularyEntry = (id: string, input: VocabularyInput) =>
  invoke<VocabularyEntry>("update_vocabulary_entry", { id, input });
export const setVocabularyEnabled = (id: string, enabled: boolean) =>
  invoke<VocabularyEntry>("set_vocabulary_enabled", { id, enabled });
export const deleteVocabularyEntry = (id: string) =>
  invoke<boolean>("delete_vocabulary_entry", { id });
export const importVocabularyContent = (format: string, content: string) =>
  invoke<VocabularyImportSummary>("import_vocabulary_content", { format, content });
export const importVocabularyFile = () =>
  invoke<VocabularyImportSummary | null>("import_vocabulary_file");
export const exportVocabularyFile = (format: "csv" | "json") =>
  invoke<VocabularyExportReceipt | null>("export_vocabulary_file", { format });


// ---------- Phase 7C: Quick Panel ----------

export const showQuickPanel = () => invoke<void>("show_quick_panel");
export const hideQuickPanel = () => invoke<void>("hide_quick_panel");
export const openQuickPanelDashboard = () => invoke<void>("open_quick_panel_dashboard");
export const openQuickPanelSettings = (section?: string) =>
  invoke<void>("open_quick_panel_settings", { section: section ?? null });
export const openQuickPanelPage = (page: string) =>
  invoke<void>("open_quick_panel_page", { page });


export const openSettingsSection = (section: string, modelId?: string) =>
  invoke<void>("open_settings_section", { section, modelId: modelId ?? null });


// ---------- Phase T2: optional native local translation ----------

export interface TranslationErrorInfo {
  code: string;
  message: string;
}

export type TranslationStatusKind = "completed" | "failed" | "skipped";

export interface TranslationEvent {
  revisionId: number;
  isFinal: boolean;
  sessionId: string;
  segmentId: string;
  segmentIndex: number;
  sourceLanguage: string;
  targetLanguage: string;
  originalText: string;
  translatedText: string | null;
  status: TranslationStatusKind;
  passthrough: boolean;
  route: string;
  error: TranslationErrorInfo | null;
  durationMs: number;
  emittedAtMs: number;
}

export interface TranslationStatus {
  enabled: boolean;
  recognitionLanguage: string;
  targetLanguage: string;
  routeSupported: boolean;
  passthrough: boolean;
  available: boolean;
  requiredModels: string[];
  missingModels: string[];
  corruptModels: string[];
  runtimeAvailable: boolean;
  runtimeVersion: string | null;
  backend: string;
  intraThreads: number;
  loadedModels: string[];
  lastError: TranslationErrorInfo | null;
}

export const getTranslationStatus = () =>
  invoke<TranslationStatus>("get_translation_status");
