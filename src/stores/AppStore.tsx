import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { listen } from "@tauri-apps/api/event";
import type { PageId } from "../app/routes";
import { normalizeLanguage, setInterfaceLanguage } from "../i18n";
import {
  getAppInfo,
  getBackendStatus,
  getEnvironment,
  getOverlayState,
  getSettings,
  getStorageInfo,
  getTranslationStatus,
  hideOverlay as hideOverlayCommand,
  listModels,
  listSessions,
  openDataDirectory as openDataDirectoryCommand,
  resetOverlayPosition as resetOverlayPositionCommand,
  resetSettings as resetSettingsCommand,
  patchLiveSettings,
  setOverlayEditing as setOverlayEditingCommand,
  showOverlay as showOverlayCommand,
  toAppError,
  updateOverlayPreferences as updateOverlayPreferencesCommand,
  type AppError,
  type AppInfo,
  type AppSettings,
  type BackendStatus,
  type EnvironmentInfo,
  type ModelsResponse,
  type OverlayState,
  type SessionSummary,
  type StorageInfo,
  type SubtitlePatch,
  type SubtitleSettings,
  type TranslationStatus,
} from "../services/tauri";

export interface AppStoreValue {
  page: PageId;
  setPage: (page: PageId) => void;
  loading: boolean;
  error: AppError | null;
  appInfo: AppInfo | null;
  environment: EnvironmentInfo | null;
  backendStatus: BackendStatus | null;
  settings: AppSettings | null;
  storageInfo: StorageInfo | null;
  models: ModelsResponse | null;
  sessions: SessionSummary[];
  overlay: OverlayState | null;
  translationStatus: TranslationStatus | null;
  reload: () => Promise<void>;
  refreshSessions: () => Promise<void>;
  saveSettings: (next: Partial<AppSettings>) => Promise<AppSettings>;
  resetSettings: () => Promise<AppSettings>;
  refreshSettings: () => Promise<AppSettings | null>;
  applySettings: (next: AppSettings) => void;
  refreshModels: () => Promise<ModelsResponse>;
  refreshTranslationStatus: () => Promise<TranslationStatus | null>;
  refreshBackendStatus: () => Promise<void>;
  refreshStorageInfo: () => Promise<void>;
  refreshOverlayState: () => Promise<void>;
  showOverlay: () => Promise<void>;
  hideOverlay: () => Promise<void>;
  updateOverlayPreferences: (patch: SubtitlePatch) => Promise<OverlayState | null>;
  resetOverlayPosition: () => Promise<void>;
  setOverlayEditing: (editing: boolean) => Promise<void>;
  openDataDirectory: () => Promise<void>;
}

const AppStoreContext = createContext<AppStoreValue | null>(null);

export function AppStoreProvider({ children }: { children: ReactNode }) {
  const [page, setPage] = useState<PageId>("transcription");
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<AppError | null>(null);
  const [appInfo, setAppInfo] = useState<AppInfo | null>(null);
  const [environment, setEnvironment] = useState<EnvironmentInfo | null>(null);
  const [backendStatus, setBackendStatus] = useState<BackendStatus | null>(null);
  const [settings, setSettings] = useState<AppSettings | null>(null);
  const [storageInfo, setStorageInfo] = useState<StorageInfo | null>(null);
  const [models, setModels] = useState<ModelsResponse | null>(null);
  const [sessions, setSessions] = useState<SessionSummary[]>([]);
  const [overlay, setOverlay] = useState<OverlayState | null>(null);
  const [translationStatus, setTranslationStatus] = useState<TranslationStatus | null>(null);

  const reload = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      // Windows are created only after setup registers managed state, so
      // initial IPC calls do not race Tauri state registration.
      const values = await Promise.all([
        getAppInfo(),
        getEnvironment(),
        getBackendStatus(),
        getSettings(),
        getStorageInfo(),
        listModels(),
        listSessions(100),
        getTranslationStatus().catch(() => null),
      ]);
      const [
        nextAppInfo,
        nextEnvironment,
        nextBackendStatus,
        nextSettings,
        nextStorageInfo,
        nextModels,
        nextSessions,
        nextTranslationStatus,
      ] = values;
      setAppInfo(nextAppInfo);
      setEnvironment(nextEnvironment);
      setBackendStatus(nextBackendStatus);
      setSettings(nextSettings);
      setInterfaceLanguage(nextSettings.language);
      setStorageInfo(nextStorageInfo);
      setModels(nextModels);
      setSessions(nextSessions);
      setTranslationStatus(nextTranslationStatus);
    } catch (cause) {
      setError(toAppError(cause));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void reload();
  }, [reload]);

  useEffect(() => {
    let disposed = false;
    let unlistenOverlay: (() => void) | null = null;
    let unlistenSubtitle: (() => void) | null = null;
    let unlistenWindow: (() => void) | null = null;
    let unlistenLanguage: (() => void) | null = null;
    let unlistenSettings: (() => void) | null = null;
    void getOverlayState()
      .then((state) => {
        if (!disposed) setOverlay(state);
      })
      .catch(() => {
        // Overlay state is optional until the overlay manager is ready.
      });
    void (async () => {
      const stopOverlay = await listen<OverlayState>("overlay-state", (message) => {
        if (!disposed) setOverlay(message.payload);
      });
      const stopSubtitle = await listen<SubtitleSettings>(
        "subtitle-settings",
        (message) => {
          if (!disposed) {
            setSettings((previous) =>
              previous ? { ...previous, subtitle: message.payload } : previous,
            );
          }
        },
      );
      const stopWindow = await listen<AppSettings["window"]>(
        "window-settings",
        (message) => {
          if (!disposed) {
            setSettings((previous) =>
              previous ? { ...previous, window: message.payload } : previous,
            );
          }
        },
      );
      const stopLanguage = await listen<string>("app-language", (message) => {
        if (disposed) return;
        const language = normalizeLanguage(message.payload);
        setInterfaceLanguage(language);
        setSettings((previous) =>
          previous ? { ...previous, language } : previous,
        );
      });
      const stopSettings = await listen<AppSettings>("app-settings", (message) => {
        if (disposed) return;
        setInterfaceLanguage(message.payload.language);
        setSettings(message.payload);
      });
      if (disposed) {
        stopOverlay();
        stopSubtitle();
        stopWindow();
        stopLanguage();
        stopSettings();
      } else {
        unlistenOverlay = stopOverlay;
        unlistenSubtitle = stopSubtitle;
        unlistenWindow = stopWindow;
        unlistenLanguage = stopLanguage;
        unlistenSettings = stopSettings;
      }
    })();
    return () => {
      disposed = true;
      if (unlistenOverlay) unlistenOverlay();
      if (unlistenSubtitle) unlistenSubtitle();
      if (unlistenWindow) unlistenWindow();
      if (unlistenLanguage) unlistenLanguage();
      if (unlistenSettings) unlistenSettings();
    };
  }, []);

  const refreshSessions = useCallback(async () => {
    try {
      const nextSessions = await listSessions(100);
      setSessions(nextSessions);
    } catch (cause) {
      setError(toAppError(cause));
    }
  }, []);

  const refreshStorageInfo = useCallback(async () => {
    try {
      setStorageInfo(await getStorageInfo());
    } catch (cause) {
      setError(toAppError(cause));
    }
  }, []);

  // A finalized/failed/interrupted session changes the dashboard and library
  // summaries. Keep them in sync with backend session events.
  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | null = null;
    void (async () => {
      const stop = await listen<{ status: string }>("session-event", (message) => {
        if (disposed) return;
        if (["completed", "interrupted", "failed"].includes(message.payload.status)) {
          void refreshSessions();
          void refreshStorageInfo();
        }
      });
      if (disposed) stop();
      else unlisten = stop;
    })();
    return () => {
      disposed = true;
      if (unlisten) unlisten();
    };
  }, [refreshSessions, refreshStorageInfo]);

  const translationRequest = useRef(0);
  const refreshTranslationStatus = useCallback(async (): Promise<TranslationStatus | null> => {
    try {
      const request = ++translationRequest.current;
      const status = await getTranslationStatus();
      if (request === translationRequest.current) setTranslationStatus(status);
      return status;
    } catch (cause) {
      setError(toAppError(cause));
      return null;
    }
  }, []);

  const saveSettings = useCallback(async (next: Partial<AppSettings>) => {
    const saved = await patchLiveSettings(next);
    setSettings(saved);
    setInterfaceLanguage(saved.language);
    void getBackendStatus().then(setBackendStatus).catch(() => {});
    if (saved.recognitionLanguage !== settings?.recognitionLanguage || saved.translationEnabled !== settings?.translationEnabled) {
      await refreshTranslationStatus();
    }
    return saved;
  }, [settings?.recognitionLanguage, settings?.translationEnabled, refreshTranslationStatus]);

  const resetSettings = useCallback(async () => {
    const defaults = await resetSettingsCommand();
    setSettings(defaults);
    setInterfaceLanguage(defaults.language);
    const status = await getBackendStatus();
    setBackendStatus(status);
    setTranslationStatus(await getTranslationStatus());
    return defaults;
  }, []);

  const applySettings = useCallback((next: AppSettings) => {
    setSettings(next);
  }, []);

  const refreshSettings = useCallback(async (): Promise<AppSettings | null> => {
    try {
      const next = await getSettings();
      setSettings(next);
      setInterfaceLanguage(next.language);
      return next;
    } catch (cause) {
      setError(toAppError(cause));
      return null;
    }
  }, []);

  const refreshModels = useCallback(async () => {
    const nextModels = await listModels();
    setModels(nextModels);
    try {
      setTranslationStatus(await getTranslationStatus());
    } catch {
      // Translation status is optional if the translation runtime is unavailable.
    }
    return nextModels;
  }, []);

  const refreshBackendStatus = useCallback(async () => {
    try {
      const status = await getBackendStatus();
      setBackendStatus(status);
    } catch (cause) {
      setError(toAppError(cause));
    }
  }, []);

  const refreshOverlayState = useCallback(async () => {
    try {
      setOverlay(await getOverlayState());
    } catch (cause) {
      setError(toAppError(cause));
    }
  }, []);

  const showOverlay = useCallback(async () => {
    try {
      setOverlay(await showOverlayCommand());
      await refreshStorageInfo();
    } catch (cause) {
      setError(toAppError(cause));
    }
  }, [refreshStorageInfo]);

  const hideOverlay = useCallback(async () => {
    try {
      setOverlay(await hideOverlayCommand());
    } catch (cause) {
      setError(toAppError(cause));
    }
  }, []);

  const updateOverlayPreferences = useCallback(
    async (patch: SubtitlePatch): Promise<OverlayState | null> => {
      try {
        const next = await updateOverlayPreferencesCommand(patch);
        setOverlay(next);
        return next;
      } catch (cause) {
        setError(toAppError(cause));
        return null;
      }
    },
    [],
  );

  const resetOverlayPosition = useCallback(async () => {
    try {
      setOverlay(await resetOverlayPositionCommand());
    } catch (cause) {
      setError(toAppError(cause));
    }
  }, []);

  const setOverlayEditing = useCallback(async (editing: boolean) => {
    try {
      setOverlay(await setOverlayEditingCommand(editing));
    } catch {
      // Editing state is a convenience; ignore if the overlay window is unavailable.
    }
  }, []);

  const openDataDirectory = useCallback(async () => {
    await openDataDirectoryCommand();
  }, []);

  const value = useMemo<AppStoreValue>(
    () => ({
      page,
      setPage,
      loading,
      error,
      appInfo,
      environment,
      backendStatus,
      settings,
      storageInfo,
      models,
      sessions,
      overlay,
      translationStatus,
      reload,
      refreshSessions,
      saveSettings,
      resetSettings,
      refreshSettings,
      applySettings,
      refreshModels,
      refreshTranslationStatus,
      refreshBackendStatus,
      refreshStorageInfo,
      refreshOverlayState,
      showOverlay,
      hideOverlay,
      updateOverlayPreferences,
      resetOverlayPosition,
      setOverlayEditing,
      openDataDirectory,
    }),
    [
      page,
      loading,
      error,
      appInfo,
      environment,
      backendStatus,
      settings,
      storageInfo,
      models,
      sessions,
      overlay,
      translationStatus,
      reload,
      refreshSessions,
      saveSettings,
      resetSettings,
      refreshSettings,
      applySettings,
      refreshModels,
      refreshTranslationStatus,
      refreshBackendStatus,
      refreshStorageInfo,
      refreshOverlayState,
      showOverlay,
      hideOverlay,
      updateOverlayPreferences,
      resetOverlayPosition,
      setOverlayEditing,
      openDataDirectory,
    ],
  );

  return <AppStoreContext.Provider value={value}>{children}</AppStoreContext.Provider>;
}

export function useAppStore(): AppStoreValue {
  const store = useContext(AppStoreContext);
  if (!store) {
    throw new Error("useAppStore must be used inside AppStoreProvider");
  }
  return store;
}
