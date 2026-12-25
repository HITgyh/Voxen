import { acceptStatus, stillTranscribing, isActive, nextMetrics } from "../services/liveControls";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { localizeBackendError } from "../i18n/errors";
import {
  firstAvailableApplication,
  selectableApplicationSources,
} from "../services/applicationSelection";
import {
  getActiveSession,
  getCaptureStatus,
  listCaptureSources,
  startMicrophone,
  startCapture as startCaptureCommand,
  stopCapture as stopCaptureCommand,
  toAppError,
  type AppError,
  type ApplicationSource,
  type CaptureErrorInfo,
  type CaptureMetrics,
  type CaptureSourcesResponse,
  type CaptureStatus,
  type LiveAsrMetrics,
  type Microphone,
  type SessionEvent,
} from "../services/tauri";

interface UseLiveCaptureOptions {
  confirmedApplicationId: string | null;
  /** Persists the selected source immediately as the active confirmed source. */
  onSelectSource: (source: ApplicationSource) => Promise<void> | void;
  onCaptureStarted?: () => void;
}


export function useLiveCapture({
  confirmedApplicationId,
  onSelectSource,
  onCaptureStarted,
}: UseLiveCaptureOptions) {
  const [status, setStatus] = useState<CaptureStatus | null>(null);
  const [metrics, setMetrics] = useState<CaptureMetrics | null>(null);
  const [liveMetrics, setLiveMetrics] = useState<LiveAsrMetrics | null>(null);
  const [sessionEvent, setSessionEvent] = useState<SessionEvent | null>(null);
  const [sources, setSources] = useState<CaptureSourcesResponse | null>(null);
  const [selectedId, setSelectedId] = useState<string | null>(confirmedApplicationId);
  const [sourcesError, setSourcesError] = useState<AppError | null>(null);
  const [error, setError] = useState<AppError | null>(null);
  const [busyAction, setBusyAction] = useState<string | null>(null);
  const [refreshing, setRefreshing] = useState(false);

  const statusRef = useRef<CaptureStatus | null>(status);
  const confirmedRef = useRef<string | null>(confirmedApplicationId);
  const selectedIdRef = useRef<string | null>(selectedId);
  const sourcesRef = useRef<CaptureSourcesResponse | null>(sources);
  const onSelectSourceRef = useRef(onSelectSource);
  const onCaptureStartedRef = useRef(onCaptureStarted);
  const autoSelectedRef = useRef<string | null>(null);
  const applyCapture = useCallback((next: CaptureStatus, sample: CaptureMetrics | null = null) => {
    if (!acceptStatus(statusRef.current, next)) return false;
    statusRef.current = next;
    setStatus(next);
    setMetrics(previous => nextMetrics(next, previous, sample));
    return true;
  }, []);
  confirmedRef.current = confirmedApplicationId;
  selectedIdRef.current = selectedId;
  sourcesRef.current = sources;
  onSelectSourceRef.current = onSelectSource;
  onCaptureStartedRef.current = onCaptureStarted;

  useEffect(() => {
    // The persisted setting is authoritative: external updates (Quick Panel,
    // another window) are reflected immediately in the selector.
    setSelectedId(confirmedApplicationId);
  }, [confirmedApplicationId]);

  const sourceRevision = useRef(0);
  const loadSources = useCallback(async (manual: boolean) => {
    const revision = ++sourceRevision.current;
    if (manual) setRefreshing(true);
    setSourcesError(null);
    try {
      const response = await listCaptureSources();
      if (revision !== sourceRevision.current) return null;
      setSources(response);
      return response;
    } catch (cause) {
      const appError = toAppError(cause);
      if (revision !== sourceRevision.current) return null;
      setSourcesError(appError);
      if (manual) setError(appError);
      return null;
    } finally {
      if (manual) setRefreshing(false);
    }
  }, []);

  useEffect(() => {
    let disposed = false;
    const unlisteners: Array<() => void> = [];

    void (async () => {
      try {
        const [snapshot, activeSession] = await Promise.all([
          getCaptureStatus(),
          getActiveSession(),
        ]);
        if (!disposed) {
          applyCapture(snapshot.status, snapshot.metrics);
          if (activeSession) setSessionEvent(activeSession);
        }
      } catch (cause) {
        if (!disposed) setError(toAppError(cause));
      }
      await loadSources(false);
    })();

    void (async () => {
      const register = async <T,>(event: string, handler: (payload: T) => void) => {
        const unlisten = await listen<T>(event, (message) => handler(message.payload));
        if (disposed) unlisten();
        else unlisteners.push(unlisten);
      };

      await register<CaptureStatus>("capture-status", (next) => {
        const previous = statusRef.current;
        if (!applyCapture(next)) return;
        if (
          previous?.sessionId &&
          next.sessionId &&
          previous.sessionId !== next.sessionId
        ) {
          setLiveMetrics(null);
        }
        if (next.lastError) {
          setError({
            code: next.lastError.code,
            message: localizeBackendError(next.lastError.code, next.lastError.message),
          });
        }
      });
      await register<CaptureMetrics>("capture-metrics", (next) => {
        const current = statusRef.current;
        setMetrics(previous => nextMetrics(current, previous, next));
      });
      await register<LiveAsrMetrics>("live-asr-metrics", (next) => {
        const currentSession = statusRef.current?.sessionId;
        if (currentSession && next.sessionId !== currentSession) return;
        setLiveMetrics(next);
      });
      await register<SessionEvent>("session-event", (next) => {
        setSessionEvent(next);
      });
    })();

    return () => {
      disposed = true;
      for (const unlisten of unlisteners) unlisten();
    };
  }, [loadSources]);

  // Periodically refresh the source list while no capture is running.
  useEffect(() => {
    const timer = window.setInterval(() => {
      const state = statusRef.current?.state;
      if (state && isActive(state)) return;
      void loadSources(false);
    }, 3500);
    return () => window.clearInterval(timer);
  }, [loadSources]);

  const selectedSource = useMemo(
    () => sources?.sources.find((source) => source.applicationId === selectedId) ?? null,
    [sources, selectedId],
  );
  const confirmedSource = useMemo(
    () =>
      sources?.sources.find(
        (source) => source.applicationId === confirmedApplicationId,
      ) ?? null,
    [sources, confirmedApplicationId],
  );

  const captureActive = status ? isActive(status.state) : false;
  const trueStatus = status;

  const refreshSources = useCallback(async () => {
    setError(null);
    await loadSources(true);
  }, [loadSources]);

  /** Selecting a valid supported source immediately persists it as confirmed. */
  const selectSource = useCallback(
    async (applicationId: string): Promise<boolean> => {
      if (isActive(statusRef.current?.state ?? "idle")) {
        setError({
          code: "source_change_while_capturing",
          message: localizeBackendError("source_change_while_capturing"),
        });
        return false;
      }
      const source =
        sourcesRef.current?.sources.find((item) => item.applicationId === applicationId) ?? null;
      if (!source) {
        setSelectedId(confirmedRef.current);
        return false;
      }
      if (!source.captureSupported) {
        setError({
          code: "application_unavailable",
          message:
            source.captureSupportReason ??
            localizeBackendError("application_unavailable"),
        });
        return false;
      }
      setBusyAction("source");
      setError(null);
      // Optimistic highlight: the click is reflected immediately; the saved
      // settings event remains authoritative if persistence fails below.
      setSelectedId(source.applicationId);
      try {
        await onSelectSourceRef.current(source);
        setSelectedId(source.applicationId);
        return true;
      } catch (cause) {
        setSelectedId(confirmedRef.current);
        setError(toAppError(cause));
        return false;
      } finally {
        setBusyAction(null);
      }
    },
    [],
  );

  // Default-selection rule: when no source has ever been saved and at least one
  // capturable application exists, select and persist the first one. A saved
  // but currently unavailable identity is never silently replaced, and nothing
  // is switched while capture is active.
  useEffect(() => {
    if (!sources) return;
    if (confirmedApplicationId) return;
    if (isActive(statusRef.current?.state ?? "idle")) return;
    const first = firstAvailableApplication(selectableApplicationSources(sources.sources));
    if (!first) return;
    if (autoSelectedRef.current === first.applicationId) return;
    autoSelectedRef.current = first.applicationId;
    void selectSource(first.applicationId);
  }, [sources, confirmedApplicationId, selectSource]);

  const startLive = useCallback(async (microphone?: Microphone): Promise<boolean> => {
    const selected =
      sourcesRef.current?.sources.find(
        (item) => item.applicationId === selectedIdRef.current,
      ) ?? null;
    const targetSource =
      selected?.captureSupported ? selected : null;
    const targetId = targetSource?.applicationId ?? confirmedRef.current;
    if (!microphone && !targetId) {
      setError({
        code: "no_confirmed_source",
        message: localizeBackendError("no_confirmed_source"),
      });
      return false;
    }
    if (!microphone && selected && !selected.captureSupported) {
      setError({
        code: "application_unavailable",
        message:
          selected.captureSupportReason ??
          localizeBackendError("application_unavailable"),
      });
      return false;
    }
    setBusyAction("start");
    setError(null);
    setLiveMetrics(null);
    setSessionEvent(null);
    try {
      // If the user chose a source and immediately pressed Start, persist the
      // selection first (no separate confirmation step) then start capture.
      if (!microphone && targetSource && targetSource.applicationId !== confirmedRef.current) {
        await onSelectSourceRef.current(targetSource);
        setSelectedId(targetSource.applicationId);
      }
      const snapshot = microphone ? await startMicrophone(microphone, false) : await startCaptureCommand(targetId!);
      applyCapture(snapshot.status, snapshot.metrics);
      const current = statusRef.current;
      if (!stillTranscribing(current, snapshot.status)) return false;
      if (!microphone) setSelectedId(targetId);
      onCaptureStartedRef.current?.();
      try {
        const active = await getActiveSession();
        if (active) setSessionEvent(active);
      } catch {
        // Session events still update the UI; a missing active snapshot is non-fatal.
      }
      return true;
    } catch (cause) {
      setError(toAppError(cause));
      return false;
    } finally {
      setBusyAction(null);
    }
  }, []);

  const stopLive = useCallback(async () => {
    setBusyAction("stop");
    setError(null);
    try {
      await stopCaptureCommand();
    } catch (cause) {
      setError(toAppError(cause));
    } finally {
      setBusyAction(null);
    }
  }, []);

  const clearError = useCallback(() => {
    setError(null);
    const previous = statusRef.current;
    if (previous?.lastError) applyCapture({ ...previous, lastError: null });
  }, []);

  return {
    status: trueStatus,
    metrics,
    liveMetrics,
    sessionEvent,
    sources,
    selectedId,
    setSelectedId,
    selectedSource,
    confirmedSource,
    confirmedApplicationId,
    captureActive,
    sourcesError,
    error,
    busyAction,
    refreshing,
    refreshSources,
    selectSource,
    startLive,
    stopLive,
    clearError,
  };
}

export function captureErrorToAppError(error: CaptureErrorInfo | null): AppError | null {
  if (!error) return null;
  return {
    code: error.code,
    message: localizeBackendError(error.code, error.message),
  };
}
