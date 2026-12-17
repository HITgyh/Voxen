import { acceptsTranslation } from "../services/translation";
import { useEffect, useReducer } from "react";
import { listen } from "@tauri-apps/api/event";
import {
  getCaptureStatus,
  type CaptureStatus,
  type TranscriptEvent,
  type TranslationEvent,
} from "../services/tauri";

const MAX_FINALS = 64;

export interface OverlayTranscriptState {
  sessionId: string | null;
  finals: TranscriptEvent[];
  partial: TranscriptEvent | null;
  translations: Record<string, TranslationEvent>;
  lastSeq: number;
  captureState: CaptureStatus["state"] | "unknown";
  captureError: { code: string; message: string } | null;
}

type Action =
  | { type: "transcript"; event: TranscriptEvent }
  | { type: "translation"; event: TranslationEvent }
  | { type: "capture"; status: CaptureStatus };

const initialState: OverlayTranscriptState = {
  sessionId: null,
  finals: [],
  partial: null,
  translations: {},
  lastSeq: 0,
  captureState: "unknown",
  captureError: null,
};

function reduceTranscript(
  state: OverlayTranscriptState,
  event: TranscriptEvent,
): OverlayTranscriptState {
  const sameSession = state.sessionId === event.sessionId;
  let base: OverlayTranscriptState = sameSession
    ? state
    : {
        ...state,
        sessionId: event.sessionId,
        finals: [],
        partial: null,
        translations: {},
        lastSeq: 0,
      };
  if (event.seq > 0 && event.seq < base.lastSeq) {
    return state;
  }
  const lastSeq = event.seq > 0 ? Math.max(base.lastSeq, event.seq) : base.lastSeq;

  if (event.isFinal) {
    if (base.finals.some((item) => item.segmentId === event.segmentId)) {
      return state;
    }
    const finals = [...base.finals, event].sort(
      (a, b) => a.segmentIndex - b.segmentIndex,
    );
    if (finals.length > MAX_FINALS) {
      finals.splice(0, finals.length - MAX_FINALS);
    }
    const partial =
      base.partial?.segmentId === event.segmentId ? null : base.partial;
    return { ...base, finals, partial, lastSeq };
  }

  if (base.finals.some((item) => item.segmentId === event.segmentId)) {
    return state;
  }
  if (
    base.partial &&
    base.partial.segmentId === event.segmentId &&
    event.revision <= base.partial.revision
  ) {
    return state;
  }
  return { ...base, partial: event, lastSeq };
}

function reducer(state: OverlayTranscriptState, action: Action): OverlayTranscriptState {
  switch (action.type) {
    case "transcript":
      return reduceTranscript(state, action.event);
    case "translation": {
      const event = action.event;
      if (state.sessionId && state.sessionId !== event.sessionId) {
        return state;
      }
      if (!acceptsTranslation(state, event)) return state;
      return {
        ...state,
        sessionId: state.sessionId ?? event.sessionId,
        translations: { ...state.translations, [event.segmentId]: event },
      };
    }
    case "capture": {
      const status = action.status;
      return {
        ...state,
        captureState: status.state,
        captureError: status.lastError
          ? { code: status.lastError.code, message: status.lastError.message }
          : null,
      };
    }
    default:
      return state;
  }
}

/// Subscribes to the same Rust-authoritative transcript/capture events as the
/// main window. It never reconciles timestamps/revisions or talks to SQLite.
export function useOverlayTranscript(): OverlayTranscriptState {
  const [state, dispatch] = useReducer(reducer, initialState);

  useEffect(() => {
    let disposed = false;
    const unlisteners: Array<() => void> = [];
    void getCaptureStatus()
      .then((snapshot) => {
        if (!disposed) dispatch({ type: "capture", status: snapshot.status });
      })
      .catch(() => {
        // The overlay still renders transcript events if capture status is unavailable.
      });

    void (async () => {
      const register = async <T,>(event: string, handler: (payload: T) => void) => {
        const unlisten = await listen<T>(event, (message) => handler(message.payload));
        if (disposed) unlisten();
        else unlisteners.push(unlisten);
      };
      await register<TranscriptEvent>("transcript-event", (payload) =>
        dispatch({ type: "transcript", event: payload }),
      );
      await register<TranslationEvent>("translation-event", (payload) =>
        dispatch({ type: "translation", event: payload }),
      );
      await register<CaptureStatus>("capture-status", (payload) =>
        dispatch({ type: "capture", status: payload }),
      );
    })();

    return () => {
      disposed = true;
      for (const unlisten of unlisteners) unlisten();
    };
  }, []);

  return state;
}
