import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "../../components/Button";
import { Icon } from "../../components/Icon";
import { SegmentedControl } from "../../components/SegmentedControl";
import { StatusPill } from "../../components/StatusPill";
import { formatDurationMs } from "../../services/format";
import { recognitionLanguageDisplayName } from "../../services/recognitionLanguages";
import {
  addSessionTag,
  copyToClipboard,
  deleteSession,
  exportSession,
  type TranslationDisplayMode,
  removeSessionTag,
  setSegmentEditedText,
  toAppError,
  updateSessionDetails,
  type ExportFormat,
  type SessionDetail,
  type TranscriptSegmentDetail,
} from "../../services/tauri";
import {
  formatClockTimestamp,
  formatFullDateTime,
  segmentWordCount,
  sessionStatusPresentation,
} from "./sessionStatus";

interface TranscriptViewerProps {
  detail: SessionDetail;
  onBack: () => void;
  onDeleted: (sessionId: string) => Promise<void> | void;
  onChanged?: () => Promise<void> | void;
  onDetailChange?: (detail: SessionDetail) => void;
}

function escapeRegExp(value: string): string {
  return value.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

async function copyTextToClipboard(text: string): Promise<boolean> {
  try {
    await copyToClipboard(text);
    return true;
  } catch {
    return false;
  }
}

export function TranscriptViewer({
  detail,
  onBack,
  onDeleted,
  onChanged,
  onDetailChange,
}: TranscriptViewerProps) {
  const { t } = useTranslation();
  const { session, segments } = detail;
  const statusPres = sessionStatusPresentation(session.status);
  const [showOriginal, setShowOriginal] = useState(false);
  const [editingMeta, setEditingMeta] = useState(false);
  const [metaTitle, setMetaTitle] = useState(session.title);
  const [metaDescription, setMetaDescription] = useState(session.description ?? "");
  const [metaBusy, setMetaBusy] = useState(false);
  const [metaError, setMetaError] = useState<string | null>(null);
  const [tagInput, setTagInput] = useState("");
  const [tagBusy, setTagBusy] = useState(false);
  const [editingSegmentId, setEditingSegmentId] = useState<string | null>(null);
  const [editText, setEditText] = useState("");
  const [editBusy, setEditBusy] = useState(false);
  const [editError, setEditError] = useState<string | null>(null);

  function displayText(segment: TranscriptSegmentDetail): string {
    return showOriginal ? segment.rawText : segment.text;
  }

  useEffect(() => {
    setMetaTitle(session.title);
    setMetaDescription(session.description ?? "");
  }, [session.id, session.title, session.description]);
  const [searchQuery, setSearchQuery] = useState("");
  const [activeMatch, setActiveMatch] = useState(0);
  const [selectedSegmentId, setSelectedSegmentId] = useState<string | null>(null);
  const [copyNotice, setCopyNotice] = useState<string | null>(null);
  const [selection, setSelection] = useState<{id: string; mode: TranslationDisplayMode} | null>(null);
  const hasTranslation = segments.some((line) => line.translatedText?.trim());
  const content = !hasTranslation ? "original" : selection?.id === session.id ? selection.mode : "bilingual";
  const contentLabel = content === "original" ? t("translation.modeOriginal")
    : content === "translation" ? t("translation.modeTranslation") : t("translation.modeBilingual");
  const [exporting, setExporting] = useState<ExportFormat | null>(null);
  const [exportNotice, setExportNotice] = useState<{
    tone: "good" | "danger";
    message: string;
  } | null>(null);
  const [confirmingDelete, setConfirmingDelete] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const [deleteError, setDeleteError] = useState<string | null>(null);
  const segmentRefs = useRef<Record<string, HTMLElement | null>>({});
  const copyTimer = useRef<number | null>(null);

  const query = searchQuery.trim();

  const matchInfo = useMemo(() => {
    if (!query) {
      return { segments: [] as Array<{ segmentId: string; count: number; firstIndex: number }>, total: 0 };
    }
    let regex: RegExp;
    try {
      regex = new RegExp(escapeRegExp(query), "gi");
    } catch {
      return { segments: [], total: 0 };
    }
    const matchingSegments: Array<{ segmentId: string; count: number; firstIndex: number }> = [];
    let total = 0;
    for (const segment of segments) {
      const found = displayText(segment).match(regex);
      const count = found ? found.length : 0;
      if (count > 0) {
        matchingSegments.push({ segmentId: segment.id, count, firstIndex: total });
        total += count;
      }
    }
    return { segments: matchingSegments, total };
  }, [query, segments, showOriginal]);

  const normalizedActiveMatch =
    matchInfo.total > 0 ? ((activeMatch % matchInfo.total) + matchInfo.total) % matchInfo.total : 0;

  const activeSegmentId = useMemo(() => {
    if (!query || matchInfo.total === 0) return null;
    const match = matchInfo.segments.find(
      (item) =>
        normalizedActiveMatch >= item.firstIndex &&
        normalizedActiveMatch < item.firstIndex + item.count,
    );
    return match?.segmentId ?? null;
  }, [matchInfo, normalizedActiveMatch, query]);

  useEffect(() => {
    setActiveMatch(0);
  }, [query]);

  useEffect(() => {
    if (activeSegmentId) {
      setSelectedSegmentId(activeSegmentId);
      const element = segmentRefs.current[activeSegmentId];
      if (element && typeof element.scrollIntoView === "function") {
        element.scrollIntoView({ behavior: "smooth", block: "center" });
      }
    }
  }, [activeSegmentId]);

  useEffect(() => {
    return () => {
      if (copyTimer.current !== null) window.clearTimeout(copyTimer.current);
    };
  }, []);

  function showCopyNotice(message: string) {
    setCopyNotice(message);
    if (copyTimer.current !== null) window.clearTimeout(copyTimer.current);
    copyTimer.current = window.setTimeout(() => setCopyNotice(null), 2200);
  }

  function highlightText(text: string): ReactNode {
    if (!query) return text;
    let regex: RegExp;
    try {
      regex = new RegExp(escapeRegExp(query), "gi");
    } catch {
      return text;
    }
    const nodes: ReactNode[] = [];
    let lastIndex = 0;
    let match: RegExpExecArray | null;
    let index = 0;
    while ((match = regex.exec(text)) !== null) {
      if (match.index > lastIndex) {
        nodes.push(text.slice(lastIndex, match.index));
      }
      nodes.push(
        <mark key={`${match.index}-${index}`} className="transcript-highlight">
          {match[0]}
        </mark>,
      );
      lastIndex = match.index + match[0].length;
      index += 1;
      if (match[0].length === 0) break;
    }
    if (lastIndex < text.length) nodes.push(text.slice(lastIndex));
    return nodes;
  }

  async function handleCopyAll() {
    const text = segments.map((segment) => displayText(segment)).join("\n");
    const ok = await copyTextToClipboard(text);
    showCopyNotice(ok ? t("transcriptViewer.copiedAll") : t("transcriptViewer.copyFailed"));
  }

  async function handleCopySegment(text: string) {
    const ok = await copyTextToClipboard(text);
    showCopyNotice(ok ? t("transcriptViewer.copiedSegment") : t("transcriptViewer.copyFailed"));
  }

  function scrollToSegment(segmentId: string) {
    setSelectedSegmentId(segmentId);
    const element = segmentRefs.current[segmentId];
    if (element && typeof element.scrollIntoView === "function") {
      element.scrollIntoView({ behavior: "smooth", block: "center" });
    }
  }

  async function handleExport(format: ExportFormat) {
    setExporting(format);
    setExportNotice(null);
    try {
      const receipt = await exportSession(session.id, format, true, true, showOriginal, content);
      if (!receipt) {
        setExportNotice({ tone: "good", message: t("transcriptViewer.exportCancelled") });
        return;
      }
      setExportNotice({
        tone: "good",
        message: t("transcriptViewer.exportDone", {
          format: format.toUpperCase(),
          version: contentLabel,
          bytes: receipt.bytesWritten.toLocaleString(),
          path: receipt.path,
        }),
      });
      await onChanged?.();
    } catch (cause) {
      const error = toAppError(cause);
      setExportNotice({ tone: "danger", message: `${error.code}: ${error.message}` });
    } finally {
      setExporting(null);
    }
  }

  async function handleSaveMetadata() {
    setMetaBusy(true);
    setMetaError(null);
    try {
      const next = await updateSessionDetails(
        session.id,
        metaTitle,
        metaDescription.trim() ? metaDescription : null,
      );
      onDetailChange?.(next);
      setEditingMeta(false);
      await onChanged?.();
    } catch (cause) {
      setMetaError(toAppError(cause).message);
    } finally {
      setMetaBusy(false);
    }
  }

  async function handleAddTag() {
    const tag = tagInput.trim();
    if (!tag) return;
    setTagBusy(true);
    setMetaError(null);
    try {
      const next = await addSessionTag(session.id, tag);
      onDetailChange?.(next);
      setTagInput("");
      await onChanged?.();
    } catch (cause) {
      setMetaError(toAppError(cause).message);
    } finally {
      setTagBusy(false);
    }
  }

  async function handleRemoveTag(tag: string) {
    setTagBusy(true);
    setMetaError(null);
    try {
      const next = await removeSessionTag(session.id, tag);
      onDetailChange?.(next);
      await onChanged?.();
    } catch (cause) {
      setMetaError(toAppError(cause).message);
    } finally {
      setTagBusy(false);
    }
  }

  function startEditSegment(segment: TranscriptSegmentDetail) {
    setEditingSegmentId(segment.id);
    setEditText(segment.text);
    setEditError(null);
  }

  async function handleSaveSegment(segmentId: string) {
    setEditBusy(true);
    setEditError(null);
    try {
      const next = await setSegmentEditedText(segmentId, editText.trim() ? editText : null);
      onDetailChange?.(next);
      setEditingSegmentId(null);
      setShowOriginal(false);
      await onChanged?.();
    } catch (cause) {
      setEditError(toAppError(cause).message);
    } finally {
      setEditBusy(false);
    }
  }

  async function handleRestoreSegment(segmentId: string) {
    setEditBusy(true);
    setEditError(null);
    try {
      const next = await setSegmentEditedText(segmentId, null);
      onDetailChange?.(next);
      setEditingSegmentId(null);
      await onChanged?.();
    } catch (cause) {
      setEditError(toAppError(cause).message);
    } finally {
      setEditBusy(false);
    }
  }

  async function handleDelete() {
    setDeleting(true);
    setDeleteError(null);
    try {
      await deleteSession(session.id);
      await onDeleted(session.id);
    } catch (cause) {
      const error = toAppError(cause);
      setDeleteError(`${error.code}: ${error.message}`);
    } finally {
      setDeleting(false);
    }
  }

  const totalSegmentWords = segments.reduce(
    (sum, segment) => sum + segmentWordCount(segment),
    0,
  );

  return (
    <div className="history-page transcript-viewer">
      <section className="viewer-toolbar card">
        <div className="viewer-toolbar__top">
          <Button variant="secondary" size="sm" onClick={onBack}>{t("history.back")}</Button>
          <div className="viewer-toolbar__actions">
            <Button variant="secondary" size="sm" onClick={() => void handleCopyAll()}>{t("transcriptViewer.copyTranscript")}</Button>
            <div className="viewer-search" role="search">
              <Icon name="search" size={14} />
              <input
                type="search"
                value={searchQuery}
                onChange={(event) => setSearchQuery(event.target.value)}
                placeholder={t("transcriptViewer.findPlaceholder")}
                aria-label={t("transcriptViewer.findPlaceholder")}
              />
              {query && (
                <span className="viewer-search__count">
                  {matchInfo.total > 0
                    ? `${normalizedActiveMatch + 1} / ${matchInfo.total}`
                    : "0 matches"}
                </span>
              )}
              <Button
                variant="ghost"
                size="sm"
                onClick={() => setActiveMatch((current) => current - 1)}
                disabled={matchInfo.total === 0}
                aria-label={t("transcriptViewer.previousMatch")}
                title={t("transcriptViewer.previousMatch")}
              >
                ↑
              </Button>
              <Button
                variant="ghost"
                size="sm"
                onClick={() => setActiveMatch((current) => current + 1)}
                disabled={matchInfo.total === 0}
                aria-label={t("transcriptViewer.nextMatch")}
                title={t("transcriptViewer.nextMatch")}
              >
                ↓
              </Button>
            </div>
            <div className="viewer-export" aria-label={t("transcriptViewer.exportAria")}>
              <select
                aria-label={t("transcriptViewer.exportVersion")}
                value={content}
                disabled={!hasTranslation || exporting !== null}
                onChange={(e) => setSelection({id: session.id, mode: e.target.value as TranslationDisplayMode})}
              >
                <option value="original">{t("translation.modeOriginal")}</option>
                <option value="bilingual">{t("translation.modeBilingual")}</option>
                <option value="translation">{t("translation.modeTranslation")}</option>
              </select>
              {(["txt", "srt", "vtt", "json"] as ExportFormat[]).map((format) => (
                <Button
                  key={format}
                  variant="secondary"
                  size="sm"
                  loading={exporting === format}
                  disabled={exporting !== null}
                  onClick={() => void handleExport(format)}
                >
                  {format.toUpperCase()}
                </Button>
              ))}
            </div>
            <span className="viewer-version-hint">{t("transcriptViewer.exportVersion")}<strong>{content === "translation" ? t("transcriptViewer.translationFallback") : showOriginal ? t("transcriptViewer.exportOriginal") : t("transcriptViewer.exportDisplay")}</strong>
            </span>
            <Button
              variant="danger"
              size="sm"
              onClick={() => {
                setConfirmingDelete(true);
                setDeleteError(null);
              }}
              disabled={session.status === "recording" || session.status === "stopping"}
            >
              <Icon name="alert" size={14} />{t("common.delete")}</Button>
          </div>
        </div>
        {(copyNotice || exportNotice || deleteError) && (
          <div className="viewer-notices">
            {copyNotice && (
              <div className="notice notice--soft compact-notice" role="status">
                <Icon name="check" size={15} />
                <span>{copyNotice}</span>
              </div>
            )}
            {exportNotice && (
              <div
                className={`notice compact-notice ${
                  exportNotice.tone === "good" ? "notice--good" : "notice--danger"
                }`}
                role="status"
              >
                <Icon name={exportNotice.tone === "good" ? "check" : "alert"} size={15} />
                <span>{exportNotice.message}</span>
              </div>
            )}
            {deleteError && (
              <div className="notice notice--danger compact-notice" role="alert">
                <Icon name="alert" size={15} />
                <span>{deleteError}</span>
              </div>
            )}
          </div>
        )}
        {confirmingDelete && (
          <div className="viewer-delete-confirm" role="alertdialog" aria-label={t("transcriptViewer.confirmDeleteSessionAria")}>
            <span>
              {t("transcriptViewer.deleteConfirm", { count: session.segmentCount })}
            </span>
            <div className="inline-actions">
              <Button
                variant="danger"
                size="sm"
                loading={deleting}
                onClick={() => void handleDelete()}
              >{t("transcriptViewer.confirmDelete")}</Button>
              <Button
                variant="secondary"
                size="sm"
                onClick={() => setConfirmingDelete(false)}
                disabled={deleting}
              >{t("common.cancel")}</Button>
            </div>
          </div>
        )}
      </section>

      <section className="card viewer-meta">
        <header className="viewer-meta__head">
          <div>
            <div className="eyebrow">{t("transcriptViewer.eyebrow")}</div>
            <h2 className="viewer-meta__title">{session.title}</h2>
            {session.description && !editingMeta && (
              <p className="viewer-meta__description">{session.description}</p>
            )}
            <div className="viewer-tags">
              {session.tags.map((tag) => (
                <span className="history-tag" key={tag}>
                  #{tag}
                  {editingMeta && (
                    <button
                      type="button"
                      className="viewer-tag-remove"
                      aria-label={`Remove tag ${tag}`}
                      disabled={tagBusy}
                      onClick={() => void handleRemoveTag(tag)}
                    >
                      ×
                    </button>
                  )}
                </span>
              ))}
              {session.tags.length === 0 && !editingMeta && (
                <span className="field__hint">{t("transcriptViewer.noTags")}</span>
              )}
            </div>
          </div>
          <div className="viewer-meta__head-actions">
            <StatusPill tone={statusPres.tone}>{statusPres.label}</StatusPill>
            <Button
              size="sm"
              variant="secondary"
              onClick={() => {
                setEditingMeta((current) => !current);
                setMetaTitle(session.title);
                setMetaDescription(session.description ?? "");
                setMetaError(null);
                setTagInput("");
              }}
              disabled={metaBusy || tagBusy}
            >
              {editingMeta ? t("transcriptViewer.closeEditor") : t("transcriptViewer.editMetadata")}
            </Button>
          </div>
        </header>
        {editingMeta && (
          <div className="viewer-meta-editor">
            <div className="field-row">
              <label className="field">
                <span className="field__label">{t("transcriptViewer.titleLabel")}</span>
                <input
                  className="input"
                  value={metaTitle}
                  maxLength={160}
                  onChange={(event) => setMetaTitle(event.target.value)}
                />
              </label>
              <label className="field">
                <span className="field__label">{t("transcriptViewer.addTag")}</span>
                <div className="inline-actions">
                  <input
                    className="input"
                    value={tagInput}
                    maxLength={32}
                    placeholder={t("transcriptViewer.tagPlaceholder")}
                    onChange={(event) => setTagInput(event.target.value)}
                    onKeyDown={(event) => {
                      if (event.key === "Enter") void handleAddTag();
                    }}
                  />
                  <Button
                    size="sm"
                    variant="secondary"
                    loading={tagBusy}
                    onClick={() => void handleAddTag()}
                  >{t("transcriptViewer.addTag")}</Button>
                </div>
                <span className="field__hint">{t("transcriptViewer.tagsHint")}</span>
              </label>
            </div>
            <label className="field">
              <span className="field__label">{t("transcriptViewer.descriptionLabel")}</span>
              <textarea
                className="input"
                rows={2}
                maxLength={2000}
                value={metaDescription}
                placeholder={t("transcriptViewer.descriptionPlaceholder")}
                onChange={(event) => setMetaDescription(event.target.value)}
              />
            </label>
            {metaError && (
              <div className="notice notice--danger compact-notice" role="alert">
                <Icon name="alert" size={15} />
                <span>{metaError}</span>
              </div>
            )}
            <div className="inline-actions">
              <Button
                size="sm"
                variant="primary"
                loading={metaBusy}
                onClick={() => void handleSaveMetadata()}
                disabled={!metaTitle.trim()}
              >{t("transcriptViewer.saveMetadata")}</Button>
              <Button
                size="sm"
                variant="ghost"
                onClick={() => {
                  setEditingMeta(false);
                  setMetaError(null);
                }}
                disabled={metaBusy}
              >{t("common.cancel")}</Button>
              <span className="action-hint">{t("transcriptViewer.metadataHint")}</span>
            </div>
          </div>
        )}
        <div className="viewer-meta__grid">
          <div>
            <span>{t(session.sourceMicrophone ? "mic.input" : "transcriptViewer.sourceApplication")}</span>
            <strong>{session.sourceMicrophone ? t("mic.label") + " · " + session.sourceMicrophone : session.sourceApplication ?? "—"}</strong>
          </div>
          <div>
            <span>{t("transcriptViewer.sourceProcess")}</span>
            <strong>
              {session.sourceProcessId !== null ? `PID ${session.sourceProcessId}` : "—"}
            </strong>
          </div>
          <div className="viewer-meta__wide">
            <span>{t("transcriptViewer.executable")}</span>
            <strong className="mono">{session.sourceExecutable ?? "—"}</strong>
          </div>
          <div>
            <span>{t("history.model")}</span>
            <strong>{session.modelId ?? "—"}</strong>
          </div>
          <div>
            <span>{t("transcriptViewer.recognitionLanguage")}</span>
            <strong>
              {session.recognitionLanguage
                ? recognitionLanguageDisplayName(session.recognitionLanguage, t)
                : "—"}
            </strong>
          </div>
          <div>
            <span>{t("transcriptViewer.engine")}</span>
            <strong>{session.engineId ?? "—"}</strong>
          </div>
          <div>
            <span>{t("transcriptViewer.started")}</span>
            <strong>{formatFullDateTime(session.startedAt)}</strong>
          </div>
          <div>
            <span>{t("transcriptViewer.ended")}</span>
            <strong>{formatFullDateTime(session.endedAt)}</strong>
          </div>
          <div>
            <span>{t("history.table.duration")}</span>
            <strong>{formatDurationMs(session.durationMs)}</strong>
          </div>
          <div>
            <span>{t("transcriptViewer.segments")}</span>
            <strong>{session.segmentCount}</strong>
          </div>
          <div>
            <span>{t("history.table.words")}</span>
            <strong>{session.wordCount || totalSegmentWords}</strong>
          </div>
          <div className="viewer-meta__wide">
            <span>{t("transcriptViewer.sessionId")}</span>
            <strong className="mono">{session.id}</strong>
          </div>
        </div>
      </section>

      <section className="card viewer-body">
        <header className="viewer-body__head">
          <div>
            <div className="eyebrow">{t("transcriptViewer.fullTranscript")}</div>
            <h2 className="card__title">
              {segments.length} {segments.length === 1 ? "segment" : "segments"}
            </h2>
          </div>
          <div className="viewer-body__controls">
            <SegmentedControl<"display" | "original">
              ariaLabel={t("transcriptViewer.versionAria")}
              value={showOriginal ? "original" : "display"}
              onChange={(value) => setShowOriginal(value === "original")}
              options={[
                { value: "display", label: t("transcriptViewer.exportDisplay") },
                { value: "original", label: t("transcriptViewer.exportOriginal") },
              ]}
            />
            <span className="viewer-body__hint">
              {showOriginal
                ? t("transcriptViewer.versionOriginalHint")
                : t("transcriptViewer.versionDisplayHint")}
            </span>
          </div>
        </header>
        {segments.length === 0 ? (
          <div className="history-empty history-empty--compact">
            <span className="history-empty__art">
              <Icon name="history" size={22} />
            </span>
            <h3>{t("transcriptViewer.noSegmentsTitle")}</h3>
            <p>
              {session.status === "interrupted"
                ? t("transcriptViewer.noSegmentsInterrupted")
                : t("transcriptViewer.noSegmentsOther")}
            </p>
          </div>
        ) : (
          <div className="viewer-segments">
            {segments.map((segment) => {
              const selected = selectedSegmentId === segment.id;
              const words = segmentWordCount(segment);
              return (
                <article
                  key={segment.id}
                  ref={(element) => {
                    segmentRefs.current[segment.id] = element;
                  }}
                  className={`viewer-segment${selected ? " viewer-segment--selected" : ""}`}
                >
                  <div className="viewer-segment__meta">
                    <button
                      type="button"
                      className="viewer-segment__index"
                      onClick={() => scrollToSegment(segment.id)}
                      title={t("transcriptViewer.scrollToSegment")}
                    >
                      #{segment.segmentIndex + 1}
                    </button>
                    <span>
                      {formatClockTimestamp(segment.startMs)} –{" "}
                      {formatClockTimestamp(segment.endMs)}
                    </span>
                    <span>
                      {words} {words === 1 ? "word" : "words"}
                    </span>
                    {segment.isEdited && (
                      <StatusPill tone="accent" dot={false}>{t("transcriptViewer.edited")}</StatusPill>
                    )}
                    {!segment.isEdited && segment.textSource === "corrected" && (
                      <StatusPill tone="muted" dot={false}>{t("transcriptViewer.vocabCorrected")}</StatusPill>
                    )}
                    <span className="viewer-segment__actions">
                      {editingSegmentId !== segment.id && (
                        <Button
                          variant="ghost"
                          size="sm"
                          onClick={() => startEditSegment(segment)}
                        >
                          {segment.isEdited ? t("transcriptViewer.editText") : t("common.edit")}
                        </Button>
                      )}
                      {segment.isEdited && editingSegmentId !== segment.id && (
                        <Button
                          variant="ghost"
                          size="sm"
                          loading={editBusy}
                          onClick={() => void handleRestoreSegment(segment.id)}
                        >{t("transcriptViewer.restoreOriginal")}</Button>
                      )}
                      <Button
                        variant="ghost"
                        size="sm"
                        onClick={() => void handleCopySegment(displayText(segment))}
                      >{t("transcriptViewer.copySegment")}</Button>
                    </span>
                  </div>
                  {editingSegmentId === segment.id ? (
                    <div className="viewer-segment__editor">
                      <textarea
                        className="input"
                        rows={3}
                        value={editText}
                        onChange={(event) => setEditText(event.target.value)}
                        aria-label={t("transcriptViewer.editSegmentAria")}
                      />
                      {editError && (
                        <div className="notice notice--danger compact-notice" role="alert">
                          <Icon name="alert" size={15} />
                          <span>{editError}</span>
                        </div>
                      )}
                      <div className="inline-actions">
                        <Button
                          variant="primary"
                          size="sm"
                          loading={editBusy}
                          onClick={() => void handleSaveSegment(segment.id)}
                        >{t("transcriptViewer.saveEdit")}</Button>
                        <Button
                          variant="ghost"
                          size="sm"
                          onClick={() => {
                            setEditingSegmentId(null);
                            setEditError(null);
                          }}
                          disabled={editBusy}
                        >{t("common.cancel")}</Button>
                        <span className="action-hint">{t("transcriptViewer.editHint")}</span>
                      </div>
                    </div>
                  ) : (
                    <>
                      <p className="viewer-segment__text">{highlightText(displayText(segment))}</p>
                      {segment.translatedText && (
                        <p className="viewer-segment__translation">
                          {segment.translatedText}
                        </p>
                      )}
                    </>
                  )}
                </article>
              );
            })}
          </div>
        )}
      </section>
    </div>
  );
}
