import { useCallback, useEffect, useMemo, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { Button } from "../../components/Button";
import { Icon } from "../../components/Icon";
import { SectionCard } from "../../components/SectionCard";
import { StatusPill } from "../../components/StatusPill";
import { formatBytes, formatDateTime, formatDurationMs } from "../../services/format";
import {
  deleteSession as deleteSessionCommand,
  getSessionDetail,
  listHistorySessions,
  toAppError,
  type AppError,
  type HistoryPageResult,
  type HistorySort,
  type SessionDetail,
  type SessionSummary,
} from "../../services/tauri";
import { useAppStore } from "../../stores/AppStore";
import { TranscriptViewer } from "./TranscriptViewer";
import { sessionStatusPresentation } from "./sessionStatus";
import { useTranslation } from "react-i18next";

const PAGE_SIZE = 20;

function startOfDayMs(value: string): number | null {
  if (!value) return null;
  const parsed = new Date(`${value}T00:00:00`).getTime();
  return Number.isFinite(parsed) ? parsed : null;
}

function endOfDayMs(value: string): number | null {
  if (!value) return null;
  const parsed = new Date(`${value}T23:59:59.999`).getTime();
  return Number.isFinite(parsed) ? parsed : null;
}

export function HistoryPage() {
  const { t } = useTranslation();
  const store = useAppStore();
  const { storageInfo, setPage } = store;

  const [searchInput, setSearchInput] = useState("");
  const [search, setSearch] = useState("");
  const [application, setApplication] = useState("");
  const [tag, setTag] = useState("");
  const [model, setModel] = useState("");
  const [dateFrom, setDateFrom] = useState("");
  const [dateTo, setDateTo] = useState("");
  const [sort, setSort] = useState<HistorySort>("newest");
  const [offset, setOffset] = useState(0);
  const [refreshTick, setRefreshTick] = useState(0);
  const [result, setResult] = useState<HistoryPageResult | null>(null);
  const [loading, setLoading] = useState(true);
  const [listError, setListError] = useState<AppError | null>(null);

  const [selectedSessionId, setSelectedSessionId] = useState<string | null>(null);
  const [detail, setDetail] = useState<SessionDetail | null>(null);
  const [detailLoading, setDetailLoading] = useState(false);
  const [detailError, setDetailError] = useState<AppError | null>(null);

  const [confirmDeleteId, setConfirmDeleteId] = useState<string | null>(null);
  const [deletingId, setDeletingId] = useState<string | null>(null);
  const [actionError, setActionError] = useState<AppError | null>(null);

  // Debounce text search before sending a query to SQLite.
  useEffect(() => {
    const timer = window.setTimeout(() => {
      setSearch(searchInput.trim());
      setOffset(0);
    }, 250);
    return () => window.clearTimeout(timer);
  }, [searchInput]);

  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | null = null;
    void (async () => {
      const stop = await listen<{ status: string }>("session-event", (message) => {
        if (disposed) return;
        if (["completed", "interrupted", "failed"].includes(message.payload.status)) {
          setRefreshTick((tick) => tick + 1);
        }
      });
      if (disposed) stop();
      else unlisten = stop;
    })();
    return () => {
      disposed = true;
      if (unlisten) unlisten();
    };
  }, []);

  useEffect(() => {
    let cancelled = false;
    setLoading(true);
    setListError(null);
    const dateFromMs = startOfDayMs(dateFrom);
    const dateToMs = endOfDayMs(dateTo);
    listHistorySessions({
      search: search || null,
      application: application || null,
      tag: tag || null,
      model: model || null,
      dateFromMs,
      dateToMs,
      sort,
      limit: PAGE_SIZE,
      offset,
    })
      .then((next) => {
        if (cancelled) return;
        setResult(next);
        if (next.sessions.length === 0 && offset > 0) {
          setOffset(Math.max(0, Math.floor(Math.max(0, next.total - 1) / PAGE_SIZE) * PAGE_SIZE));
        }
      })
      .catch((cause) => {
        if (!cancelled) setListError(toAppError(cause));
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [search, application, tag, model, dateFrom, dateTo, sort, offset, refreshTick]);

  const filtersActive = Boolean(search || application || tag || model || dateFrom || dateTo);
  const applications = useMemo(() => {
    const values = result?.applications ?? [];
    if (application && !values.includes(application)) {
      return [...values, application].sort((a, b) => a.localeCompare(b));
    }
    return values;
  }, [application, result?.applications]);
  const tags = useMemo(() => {
    const values = result?.tags ?? [];
    if (tag && !values.includes(tag)) {
      return [...values, tag].sort((a, b) => a.localeCompare(b));
    }
    return values;
  }, [tag, result?.tags]);
  const modelsAvailable = useMemo(() => {
    const values = result?.models ?? [];
    if (model && !values.includes(model)) {
      return [...values, model].sort((a, b) => a.localeCompare(b));
    }
    return values;
  }, [model, result?.models]);

  const openSession = useCallback(async (sessionId: string) => {
    setSelectedSessionId(sessionId);
    setDetail(null);
    setDetailError(null);
    setDetailLoading(true);
    setConfirmDeleteId(null);
    try {
      setDetail(await getSessionDetail(sessionId));
    } catch (cause) {
      setDetailError(toAppError(cause));
    } finally {
      setDetailLoading(false);
    }
  }, []);

  const refreshAll = useCallback(async () => {
    setRefreshTick((tick) => tick + 1);
    await Promise.all([store.refreshSessions(), store.refreshStorageInfo()]);
  }, [store]);

  async function handleDelete(sessionId: string) {
    setDeletingId(sessionId);
    setActionError(null);
    try {
      await deleteSessionCommand(sessionId);
      setConfirmDeleteId(null);
      if (selectedSessionId === sessionId) {
        setSelectedSessionId(null);
        setDetail(null);
      }
      await refreshAll();
    } catch (cause) {
      setActionError(toAppError(cause));
    } finally {
      setDeletingId(null);
    }
  }

  function clearFilters() {
    setSearchInput("");
    setSearch("");
    setApplication("");
    setTag("");
    setModel("");
    setDateFrom("");
    setDateTo("");
    setSort("newest");
    setOffset(0);
  }

  if (selectedSessionId) {
    if (detail && detail.session.id === selectedSessionId) {
      return (
        <TranscriptViewer
          detail={detail}
          onDetailChange={(next) => setDetail(next)}
          onBack={() => {
            setSelectedSessionId(null);
            setDetail(null);
            setDetailError(null);
          }}
          onChanged={async () => {
            await refreshAll();
          }}
          onDeleted={async () => {
            setSelectedSessionId(null);
            setDetail(null);
            setDetailError(null);
            await refreshAll();
          }}
        />
      );
    }
    return (
      <div className="history-page">
        <section className="card viewer-toolbar">
          <Button variant="secondary" size="sm" onClick={() => setSelectedSessionId(null)}>{t("history.back")}</Button>
        </section>
        {detailLoading && (
          <div className="history-empty card">
            <h3>{t("history.loadingTranscript")}</h3>
            <p>{t("history.loadingTranscriptCopy")}</p>
          </div>
        )}
        {detailError && (
          <div className="notice notice--danger" role="alert">
            <Icon name="alert" size={15} />
            <div className="live-error__body">
              <strong>{detailError.code}</strong>
              <span>{detailError.message}</span>
            </div>
            <Button
              size="sm"
              variant="secondary"
              onClick={() => void openSession(selectedSessionId)}
            >{t("common.retry")}</Button>
          </div>
        )}
      </div>
    );
  }

  const total = result?.total ?? 0;
  const page = Math.floor(offset / PAGE_SIZE);
  const totalPages = Math.max(1, Math.ceil(total / PAGE_SIZE));
  const fromIndex = total === 0 ? 0 : offset + 1;
  const toIndex = Math.min(offset + PAGE_SIZE, total);
  const isEmptyLibrary =
    !filtersActive && (result?.sessions.length ?? 0) === 0 && (storageInfo?.sessionCount ?? 0) === 0;

  return (
    <div className="history-page">
      <section className="history-summary">
        <div className="mini-stat">
          <span className="mini-stat__label">{t("history.savedSessions")}</span>
          <span className="mini-stat__value">{storageInfo?.sessionCount ?? result?.total ?? 0}</span>
        </div>
        <div className="mini-stat">
          <span className="mini-stat__label">{t("history.transcriptSegments")}</span>
          <span className="mini-stat__value">{storageInfo?.segmentCount ?? 0}</span>
        </div>
        <div className="mini-stat">
          <span className="mini-stat__label">{t("history.databaseSize")}</span>
          <span className="mini-stat__value">{formatBytes(storageInfo?.fileSizeBytes ?? 0)}</span>
        </div>
        <div className="mini-stat">
          <span className="mini-stat__label">{t("history.searchIndex")}</span>
          <span className="mini-stat__value mini-stat__value--small">
            SQLite {storageInfo?.ftsEnabled ? "FTS5" : t("history.searchEngineLike")}
          </span>
        </div>
      </section>

      <SectionCard
        eyebrow={t("history.eyebrow")}
        title={t("history.title")}
        subtitle={t("history.subtitle", { engine: result?.searchEngine === "fts5" ? t("history.searchEngineFts") : t("history.searchEngineLike") })}
        action={
          <div className="history-actions">
            <Button
              size="sm"
              variant="ghost"
              onClick={() => void refreshAll()}
              loading={loading && result !== null}
            >
              <Icon name="refresh" size={14} />{t("common.refresh")}</Button>
          </div>
        }
      >
        <div className="history-filters">
          <label className="search-field history-search">
            <Icon name="search" size={15} />
            <input
              type="search"
              value={searchInput}
              onChange={(event) => setSearchInput(event.target.value)}
              placeholder={t("history.searchPlaceholder")}
              aria-label={t("history.searchPlaceholder")}
            />
          </label>
          <label className="history-filter">
            <span className="history-filter__label">{t("history.application")}</span>
            <select
              className="select"
              value={application}
              onChange={(event) => {
                setApplication(event.target.value);
                setOffset(0);
              }}
              aria-label={t("history.filterByApplication")}
            >
              <option value="">{t("history.allApplications")}</option>
              {applications.map((app) => (
                <option key={app} value={app}>
                  {app}
                </option>
              ))}
            </select>
          </label>
          <label className="history-filter">
            <span className="history-filter__label">{t("history.tag")}</span>
            <select
              className="select"
              value={tag}
              onChange={(event) => {
                setTag(event.target.value);
                setOffset(0);
              }}
              aria-label={t("history.filterByTag")}
            >
              <option value="">{t("history.allTags")}</option>
              {tags.map((item) => (
                <option key={item} value={item}>
                  #{item}
                </option>
              ))}
            </select>
          </label>
          <label className="history-filter">
            <span className="history-filter__label">{t("history.model")}</span>
            <select
              className="select"
              value={model}
              onChange={(event) => {
                setModel(event.target.value);
                setOffset(0);
              }}
              aria-label={t("history.filterByModel")}
            >
              <option value="">{t("history.allModels")}</option>
              {modelsAvailable.map((item) => (
                <option key={item} value={item}>
                  {item}
                </option>
              ))}
            </select>
          </label>
          <label className="history-filter">
            <span className="history-filter__label">{t("history.from")}</span>
            <input
              className="input"
              type="date"
              value={dateFrom}
              max={dateTo || undefined}
              onChange={(event) => {
                setDateFrom(event.target.value);
                setOffset(0);
              }}
              aria-label={t("history.filterFrom")}
            />
          </label>
          <label className="history-filter">
            <span className="history-filter__label">{t("history.to")}</span>
            <input
              className="input"
              type="date"
              value={dateTo}
              min={dateFrom || undefined}
              onChange={(event) => {
                setDateTo(event.target.value);
                setOffset(0);
              }}
              aria-label={t("history.filterTo")}
            />
          </label>
          <label className="history-filter">
            <span className="history-filter__label">{t("history.sort")}</span>
            <select
              className="select"
              value={sort}
              onChange={(event) => {
                setSort(event.target.value as HistorySort);
                setOffset(0);
              }}
              aria-label={t("history.sortAria")}
            >
              <option value="newest">{t("history.sortNewest")}</option>
              <option value="oldest">{t("history.sortOldest")}</option>
              <option value="duration_desc">{t("history.sortLongest")}</option>
              <option value="duration_asc">{t("history.sortShortest")}</option>
            </select>
          </label>
          {filtersActive && (
            <Button
              size="sm"
              variant="ghost"
              className="history-clear-filters"
              onClick={clearFilters}
            >{t("history.clearFilters")}</Button>
          )}
        </div>

        {actionError && (
          <div className="notice notice--danger compact-notice" role="alert">
            <Icon name="alert" size={15} />
            <div className="live-error__body">
              <strong>{actionError.code}</strong>
              <span>{actionError.message}</span>
            </div>
            <Button size="sm" variant="ghost" onClick={() => setActionError(null)}>{t("common.dismiss")}</Button>
          </div>
        )}

        {listError && (
          <div className="notice notice--danger compact-notice" role="alert">
            <Icon name="alert" size={15} />
            <div className="live-error__body">
              <strong>{listError.code}</strong>
              <span>{listError.message}</span>
            </div>
            <Button size="sm" variant="secondary" onClick={() => setRefreshTick((t) => t + 1)}>{t("common.retry")}</Button>
          </div>
        )}

        {loading && !result ? (
          <div className="history-empty">
            <span className="history-empty__art">
              <Icon name="refresh" size={22} />
            </span>
            <h3>{t("history.loadingSessions")}</h3>
            <p>{t("history.loadingSessionsCopy")}</p>
          </div>
        ) : result && result.sessions.length === 0 ? (
          isEmptyLibrary ? (
            <div className="history-empty">
              <span className="history-empty__art">
                <Icon name="history" size={26} />
              </span>
              <h3>{t("history.emptyTitle")}</h3>
              <p>{t("history.emptyCopy")}</p>
              <Button variant="secondary" onClick={() => setPage("transcription")}>
                <Icon name="live" size={15} />{t("history.emptyGoLive")}</Button>
            </div>
          ) : (
            <div className="history-empty history-empty--compact">
              <span className="history-empty__art">
                <Icon name="search" size={22} />
              </span>
              <h3>{t("history.noMatchTitle")}</h3>
              <p>{t("history.noMatchCopy")}</p>
              <Button variant="secondary" size="sm" onClick={clearFilters}>{t("history.clearFilters")}</Button>
            </div>
          )
        ) : result ? (
          <>
            <div className="table-wrap history-table-wrap">
              <table className="data-table history-table">
                <thead>
                  <tr>
                    <th>{t("history.table.session")}</th>
                    <th>{t("history.table.source")}</th>
                    <th>{t("history.table.recorded")}</th>
                    <th>{t("history.table.duration")}</th>
                    <th>{t("history.table.words")}</th>
                    <th>{t("dashboard.preview")}</th>
                    <th aria-label={t("history.table.actions")} />
                  </tr>
                </thead>
                <tbody>
                  {result.sessions.map((session: SessionSummary) => {
                    const status = sessionStatusPresentation(session.status);
                    const active = session.status === "recording" || session.status === "stopping";
                    return (
                      <tr key={session.id} className="history-row">
                        <td>
                          <button
                            type="button"
                            className="history-title-button"
                            onClick={() => void openSession(session.id)}
                          >
                            <span className="table-title">{session.title}</span>
                          </button>
                          <span className="table-sub">
                            {session.segmentCount} segment{session.segmentCount === 1 ? "" : "s"} ·{" "}
                            {session.wordCount} word{session.wordCount === 1 ? "" : "s"}
                          </span>
                          {session.tags.length > 0 && (
                            <span className="history-tags">
                              {session.tags.map((item) => (
                                <span className="history-tag" key={item}>
                                  #{item}
                                </span>
                              ))}
                            </span>
                          )}
                        </td>
                        <td>
                          <span className="history-source">
                            {session.sourceMicrophone ? t("mic.label") + " · " + session.sourceMicrophone : session.sourceApplication ?? "—"}
                            {session.sourceProcessId !== null && (
                              <span className="table-sub">PID {session.sourceProcessId}</span>
                            )}
                          </span>
                        </td>
                        <td>
                          <span className="history-date">{formatDateTime(session.startedAt)}</span>
                          <span className="table-sub">
                            <StatusPill tone={status.tone} dot={false}>
                              {status.label}
                            </StatusPill>
                          </span>
                        </td>
                        <td>{formatDurationMs(session.durationMs)}</td>
                        <td>{session.wordCount}</td>
                        <td className="table-preview">
                          <span title={session.preview}>{session.preview || "—"}</span>
                        </td>
                        <td>
                          <div className="history-row__actions">
                            <Button
                              size="sm"
                              variant="secondary"
                              onClick={() => void openSession(session.id)}
                            >{t("common.open")}</Button>
                            {confirmDeleteId === session.id ? (
                              <>
                                <Button
                                  size="sm"
                                  variant="danger"
                                  loading={deletingId === session.id}
                                  onClick={() => void handleDelete(session.id)}
                                >{t("common.confirm")}</Button>
                                <Button
                                  size="sm"
                                  variant="ghost"
                                  disabled={deletingId === session.id}
                                  onClick={() => setConfirmDeleteId(null)}
                                >{t("common.cancel")}</Button>
                              </>
                            ) : (
                              <Button
                                size="sm"
                                variant="ghost"
                                disabled={active || deletingId !== null}
                                title={
                                  active
                                    ? t("history.deleteActiveHint")
                                    : t("history.deleteHint")
                                }
                                onClick={() => setConfirmDeleteId(session.id)}
                              >{t("common.delete")}</Button>
                            )}
                          </div>
                        </td>
                      </tr>
                    );
                  })}
                </tbody>
              </table>
            </div>
            <div className="history-pagination">
              <span className="history-pagination__info">
                {total === 1
                  ? t("history.showingOne", { from: fromIndex, to: toIndex, total })
                  : t("history.showingMany", { from: fromIndex, to: toIndex, total })}
                {loading ? t("history.updatingSuffix") : ""}
              </span>
              <div className="inline-actions">
                <Button
                  size="sm"
                  variant="secondary"
                  disabled={offset === 0}
                  onClick={() => setOffset(Math.max(0, offset - PAGE_SIZE))}
                >{t("history.previous")}</Button>
                <span className="history-pagination__page">
                  Page {page + 1} of {totalPages}
                </span>
                <Button
                  size="sm"
                  variant="secondary"
                  disabled={offset + PAGE_SIZE >= total}
                  onClick={() => setOffset(offset + PAGE_SIZE)}
                >{t("history.next")}</Button>
              </div>
            </div>
          </>
        ) : null}
      </SectionCard>
    </div>
  );
}
