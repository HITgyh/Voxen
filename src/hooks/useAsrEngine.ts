import { acceptsTranslation } from "../services/translation";
import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import {
  acceptModelLicense,
  cancelModelDownload,
  downloadModel as downloadModelCommand,
  getAsrStatus,
  getModelDownloadStatus,
  loadAsrModel,
  openModelLicense,
  pickWavFile,
  removeModel as removeModelCommand,
  startTestTranscription,
  stopTranscription,
  toAppError,
  unloadAsrModel,
  verifyModel as verifyModelCommand,
  type AppError,
  type AppSettings,
  type AsrErrorInfo,
  type AsrMetrics,
  type AsrStatus,
  type ModelDownloadEvent,
  type ModelVerification,
  type TranscriptEvent,
  type TranslationEvent,
  type WavTestStarted,
} from "../services/tauri";

export interface TranscriptView {
  sessionId: string | null;
  finals: TranscriptEvent[];
  partial: TranscriptEvent | null;
  translations: Record<string, TranslationEvent>;
}

interface UseAsrEngineOptions {
  modelId: string | null;
  onModelsChanged: () => Promise<unknown> | void;
  onSettingsChanged: (settings: AppSettings) => void;
  onEngineChanged: () => Promise<unknown> | void;
}

export function useAsrEngine({
  modelId,
  onModelsChanged,
  onSettingsChanged,
  onEngineChanged,
}: UseAsrEngineOptions) {
  const [status, setStatus] = useState<AsrStatus | null>(null);
  const [metrics, setMetrics] = useState<AsrMetrics | null>(null);
  const [transcript, setTranscript] = useState<TranscriptView>({
    sessionId: null,
    finals: [],
    partial: null,
    translations: {},
  });
  const [started, setStarted] = useState<WavTestStarted | null>(null);
  const [download, setDownload] = useState<ModelDownloadEvent | null>(null);
  const [error, setError] = useState<AppError | null>(null);
  const [busyAction, setBusyAction] = useState<string | null>(null);

  const modelIdRef = useRef(modelId);
  const onModelsChangedRef = useRef(onModelsChanged);
  const onSettingsChangedRef = useRef(onSettingsChanged);
  const onEngineChangedRef = useRef(onEngineChanged);
  modelIdRef.current = modelId;
  onModelsChangedRef.current = onModelsChanged;
  onSettingsChangedRef.current = onSettingsChanged;
  onEngineChangedRef.current = onEngineChanged;

  useEffect(() => {
    let disposed = false;
    const unlisteners: Array<() => void> = [];

    void (async () => {
      try {
        const initial = await getAsrStatus();
        if (!disposed) setStatus(initial);
        if (modelIdRef.current) {
          const lastDownload = await getModelDownloadStatus(modelIdRef.current);
          if (!disposed && lastDownload) setDownload(lastDownload);
        }
      } catch (cause) {
        if (!disposed) setError(toAppError(cause));
      }
    })();

    void (async () => {
      const register = async <T,>(event: string, handler: (payload: T) => void) => {
        const unlisten = await listen<T>(event, (message) => handler(message.payload));
        if (disposed) unlisten();
        else unlisteners.push(unlisten);
      };

      await register<AsrStatus>("asr-status", (next) => {
        setStatus(next);
        if (next.lastError) {
          setError({ code: next.lastError.code, message: next.lastError.message });
        }
      });

      await register<TranscriptEvent>("transcript-event", (incoming) => {
        setTranscript((previous) => {
          const base: TranscriptView =
            previous.sessionId === incoming.sessionId
              ? previous
              : {
                  sessionId: incoming.sessionId,
                  finals: [],
                  partial: null,
                  translations: {},
                };

          if (incoming.isFinal) {
            // Rust is authoritative: simply display the confirmed segment once.
            if (base.finals.some((item) => item.segmentId === incoming.segmentId)) {
              return base;
            }
            const finals = [...base.finals, incoming].sort(
              (a, b) => a.segmentIndex - b.segmentIndex,
            );
            const partial =
              base.partial?.segmentId === incoming.segmentId ? null : base.partial;
            return { ...base, finals, partial };
          }

          // Confirmed segments are never replaced by provisional events.
          if (base.finals.some((item) => item.segmentId === incoming.segmentId)) {
            return base;
          }
          if (
            base.partial &&
            base.partial.segmentId === incoming.segmentId &&
            incoming.revision <= base.partial.revision
          ) {
            return base;
          }
          return { ...base, partial: incoming };
        });
      });

      await register<TranslationEvent>("translation-event", (incoming) => {
        setTranscript((previous) => {
          if (
            previous.sessionId &&
            previous.sessionId !== incoming.sessionId
          ) {
            return previous;
          }
          if (!acceptsTranslation(previous, incoming)) return previous;
          return {
            ...previous,
            sessionId: previous.sessionId ?? incoming.sessionId,
            translations: {
              ...previous.translations,
              [incoming.segmentId]: incoming,
            },
          };
        });
      });

      await register<AsrMetrics>("asr-metrics", (next) => setMetrics(next));
      await register<AsrErrorInfo>("asr-error", (next) =>
        setError({ code: next.code, message: next.message }),
      );
      await register<ModelDownloadEvent>("model-download", (next) => {
        if (next.modelId !== modelIdRef.current) return;
        setDownload(next);
        if (next.phase === "installed") void onModelsChangedRef.current();
      });
    })();

    return () => {
      disposed = true;
      for (const unlisten of unlisteners) unlisten();
    };
  }, []);

  const withAction = useCallback(
    async <T,>(name: string, action: () => Promise<T>): Promise<T | null> => {
      setBusyAction(name);
      setError(null);
      try {
        return await action();
      } catch (cause) {
        setError(toAppError(cause));
        return null;
      } finally {
        setBusyAction(null);
      }
    },
    [],
  );

  const refreshStatus = useCallback(async () => {
    try {
      setStatus(await getAsrStatus());
    } catch (cause) {
      setError(toAppError(cause));
    }
  }, []);

  const loadModel = useCallback(async () => {
    const next = await withAction("load", () => loadAsrModel(modelId ?? undefined));
    if (next) {
      setStatus(next);
      await onEngineChangedRef.current();
    }
  }, [modelId, withAction]);

  const unloadModel = useCallback(async () => {
    const next = await withAction("unload", () => unloadAsrModel());
    if (next) {
      setStatus(next);
      setStarted(null);
      await onEngineChangedRef.current();
    }
  }, [withAction]);

  const startWav = useCallback(
    async (wavPath: string, realtimePaced: boolean) => {
      const result = await withAction("start", async () => {
        setMetrics(null);
        setTranscript({ sessionId: null, finals: [], partial: null, translations: {} });
        return startTestTranscription(wavPath, realtimePaced);
      });
      if (result) {
        setStarted(result);
        setTranscript({ sessionId: result.sessionId, finals: [], partial: null, translations: {} });
        await onEngineChangedRef.current();
      }
      return result;
    },
    [withAction],
  );

  const stop = useCallback(async () => {
    setError(null);
    try {
      await stopTranscription();
    } catch (cause) {
      setError(toAppError(cause));
    }
  }, []);

  const pickWav = useCallback(async (): Promise<string | null> => {
    try {
      return await pickWavFile();
    } catch (cause) {
      setError(toAppError(cause));
      return null;
    }
  }, []);

  const acceptLicense = useCallback(
    async (targetModelId: string) => {
      const settings = await withAction("license", () => acceptModelLicense(targetModelId));
      if (settings) onSettingsChangedRef.current(settings);
      return settings;
    },
    [withAction],
  );

  const startDownload = useCallback(
    async (targetModelId: string) => {
      const event = await withAction("download", () => downloadModelCommand(targetModelId));
      if (event) setDownload(event);
      return event;
    },
    [withAction],
  );

  const cancelDownload = useCallback(async (targetModelId: string) => {
    try {
      await cancelModelDownload(targetModelId);
    } catch (cause) {
      setError(toAppError(cause));
    }
  }, []);

  const verifyModel = useCallback(
    async (targetModelId: string): Promise<ModelVerification | null> => {
      return await withAction("verify", () => verifyModelCommand(targetModelId));
    },
    [withAction],
  );

  const removeModel = useCallback(
    async (targetModelId: string) => {
      const response = await withAction("remove", () => removeModelCommand(targetModelId));
      if (response) {
        await onModelsChangedRef.current();
      }
      return response;
    },
    [withAction],
  );

  const openLicense = useCallback(async (targetModelId: string) => {
    try {
      await openModelLicense(targetModelId);
    } catch (cause) {
      setError(toAppError(cause));
    }
  }, []);

  const clearError = useCallback(() => setError(null), []);
  const resetTranscript = useCallback(() => {
    setTranscript({ sessionId: null, finals: [], partial: null, translations: {} });
  }, []);

  return {
    status,
    metrics,
    transcript,
    started,
    download,
    error,
    busyAction,
    refreshStatus,
    loadModel,
    unloadModel,
    startWav,
    stop,
    pickWav,
    acceptLicense,
    startDownload,
    cancelDownload,
    verifyModel,
    removeModel,
    openLicense,
    clearError,
    resetTranscript,
  };
}
