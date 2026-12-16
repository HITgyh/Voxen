import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "../../components/Button";
import { Icon } from "../../components/Icon";
import { SectionCard } from "../../components/SectionCard";
import { StatusPill } from "../../components/StatusPill";
import { Toggle } from "../../components/Toggle";
import {
  createVocabularyEntry,
  deleteVocabularyEntry,
  exportVocabularyFile,
  importVocabularyFile,
  listVocabulary,
  setVocabularyEnabled,
  toAppError,
  updateVocabularyEntry,
  type VocabularyCategory,
  type VocabularyEntry,
  type VocabularyListResult,
} from "../../services/tauri";

interface VocabularySectionProps {
  correctionEnabled: boolean;
  onCorrectionChange: (enabled: boolean) => void;
}

const CATEGORY_FALLBACK: Array<{ id: VocabularyCategory; label: string }> = [
  { id: "artificial_intelligence", label: "Artificial Intelligence" },
  { id: "computer_science", label: "Computer Science" },
  { id: "mathematics", label: "Mathematics" },
  { id: "physics", label: "Physics" },
  { id: "chemistry", label: "Chemistry" },
  { id: "general_academic", label: "General Academic English" },
];

interface FormState {
  id: string | null;
  term: string;
  category: VocabularyCategory;
  enabled: boolean;
}

const EMPTY_FORM: FormState = {
  id: null,
  term: "",
  category: "artificial_intelligence",
  enabled: true,
};

export function VocabularySection({
  correctionEnabled,
  onCorrectionChange,
}: VocabularySectionProps) {
  const { t } = useTranslation();
  const [data, setData] = useState<VocabularyListResult | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<{ tone: "good" | "danger"; message: string } | null>(null);
  const [searchInput, setSearchInput] = useState("");
  const [search, setSearch] = useState("");
  const [categoryFilter, setCategoryFilter] = useState<VocabularyCategory | "">("");
  const [enabledFilter, setEnabledFilter] = useState<"all" | "enabled" | "disabled">("all");
  const [form, setForm] = useState<FormState>(EMPTY_FORM);
  const [savingTerm, setSavingTerm] = useState(false);
  const [formError, setFormError] = useState<string | null>(null);
  const [refreshTick, setRefreshTick] = useState(0);
  const [confirmDeleteId, setConfirmDeleteId] = useState<string | null>(null);
  const [busyId, setBusyId] = useState<string | null>(null);
  const [importing, setImporting] = useState(false);
  const [exporting, setExporting] = useState<"csv" | "json" | null>(null);

  useEffect(() => {
    const timer = window.setTimeout(() => setSearch(searchInput.trim()), 200);
    return () => window.clearTimeout(timer);
  }, [searchInput]);

  useEffect(() => {
    let cancelled = false;
    setLoading(true);
    setError(null);
    listVocabulary({
      search: search || null,
      category: categoryFilter || null,
      enabled: enabledFilter === "all" ? null : enabledFilter === "enabled",
    })
      .then((next) => {
        if (!cancelled) setData(next);
      })
      .catch((cause) => {
        if (!cancelled) setError(toAppError(cause).message);
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [search, categoryFilter, enabledFilter, refreshTick]);

  const refresh = useCallback(() => setRefreshTick((tick) => tick + 1), []);

  const categoryLabel = (id: VocabularyCategory) =>
    t(`vocab.category.${id}`, {
      defaultValue:
        data?.categories.find((category) => category.id === id)?.label ??
        CATEGORY_FALLBACK.find((category) => category.id === id)?.label ??
        id,
    });

  async function handleSubmit() {
    const term = form.term.trim();
    if (!term) {
      setFormError(t("vocab.importErrorEmptyTerm"));
      return;
    }
    setSavingTerm(true);
    setFormError(null);
    setNotice(null);
    try {
      const input = { term, category: form.category, enabled: form.enabled };
      if (form.id) {
        await updateVocabularyEntry(form.id, input);
        setNotice({ tone: "good", message: t("vocab.updatedNotice") });
      } else {
        await createVocabularyEntry(input);
        setNotice({ tone: "good", message: t("vocab.addedNotice") });
      }
      setForm(EMPTY_FORM);
      refresh();
    } catch (cause) {
      setFormError(toAppError(cause).message);
    } finally {
      setSavingTerm(false);
    }
  }

  async function handleToggle(entry: VocabularyEntry) {
    setBusyId(entry.id);
    setNotice(null);
    try {
      await setVocabularyEnabled(entry.id, !entry.enabled);
      refresh();
    } catch (cause) {
      setNotice({ tone: "danger", message: toAppError(cause).message });
    } finally {
      setBusyId(null);
    }
  }

  async function handleDelete(id: string) {
    setBusyId(id);
    setNotice(null);
    try {
      await deleteVocabularyEntry(id);
      setConfirmDeleteId(null);
      if (form.id === id) setForm(EMPTY_FORM);
      setNotice({ tone: "good", message: t("vocab.deletedNotice") });
      refresh();
    } catch (cause) {
      setNotice({ tone: "danger", message: toAppError(cause).message });
    } finally {
      setBusyId(null);
    }
  }

  async function handleImport() {
    setImporting(true);
    setNotice(null);
    setError(null);
    try {
      const summary = await importVocabularyFile();
      if (!summary) return;
      setNotice({
        tone: summary.warnings.length > 0 ? "danger" : "good",
        message:
          t("vocab.importDone", {
            added: summary.added,
            updated: summary.updated,
            skipped: summary.skipped,
            total: summary.total,
          }) + (summary.warnings.length > 0 ? ` ${summary.warnings.slice(0, 3).join(" ")}` : ""),
      });
      refresh();
    } catch (cause) {
      setNotice({ tone: "danger", message: toAppError(cause).message });
    } finally {
      setImporting(false);
    }
  }

  async function handleExport(format: "csv" | "json") {
    setExporting(format);
    setNotice(null);
    try {
      const receipt = await exportVocabularyFile(format);
      if (!receipt) return;
      setNotice({
        tone: "good",
        message: t("vocab.exportDone", {
          count: receipt.count,
          format: receipt.format.toUpperCase(),
          bytes: receipt.bytesWritten.toLocaleString(),
          path: receipt.path,
        }),
      });
    } catch (cause) {
      setNotice({ tone: "danger", message: toAppError(cause).message });
    } finally {
      setExporting(null);
    }
  }

  const categories = data?.categories ?? CATEGORY_FALLBACK.map((c) => ({ ...c, count: 0 }));
  const entries = data?.entries ?? [];

  return (
    <SectionCard
      eyebrow={t("settings.section.vocabulary")}
      title={t("vocab.title")}
      subtitle={t("vocab.subtitle")}
    >
      <Toggle
        label={t("vocab.correctionToggle")}
        description={t("vocab.correctionDesc")}
        checked={correctionEnabled}
        onChange={onCorrectionChange}
      />

      <div className="notice notice--soft">
        <Icon name="shield" size={15} />
        <span>{t("vocab.notice")}</span>
      </div>

      {notice && (
        <div
          className={`notice ${notice.tone === "good" ? "notice--good" : "notice--danger"} compact-notice`}
          role={notice.tone === "danger" ? "alert" : "status"}
        >
          <Icon name={notice.tone === "good" ? "check" : "alert"} size={15} />
          <span>{notice.message}</span>
        </div>
      )}

      <div className="vocab-toolbar">
        <div className="vocab-search">
          <Icon name="search" size={14} />
          <input
            type="search"
            value={searchInput}
            onChange={(event) => setSearchInput(event.target.value)}
            placeholder={t("vocab.searchPlaceholder")}
            aria-label={t("vocab.searchAria")}
          />
        </div>
        <select
          className="select"
          value={categoryFilter}
          onChange={(event) => setCategoryFilter(event.target.value as VocabularyCategory | "")}
          aria-label={t("vocab.filterCategoryAria")}
        >
          <option value="">{t("common.allCategories")}</option>
          {categories.map((category) => (
            <option key={category.id} value={category.id}>
              {t(`vocab.category.${category.id}`, { defaultValue: category.label })} ({category.count})
            </option>
          ))}
        </select>
        <select
          className="select"
          value={enabledFilter}
          onChange={(event) =>
            setEnabledFilter(event.target.value as "all" | "enabled" | "disabled")
          }
          aria-label={t("vocab.filterEnabledAria")}
        >
          <option value="all">{t("common.allStates")}</option>
          <option value="enabled">{t("common.enabledOnly")}</option>
          <option value="disabled">{t("common.disabledOnly")}</option>
        </select>
      </div>

      <div className="vocab-import-export">
        <Button size="sm" variant="secondary" onClick={() => void handleImport()} loading={importing}>
          <Icon name="folder" size={14} />{t("vocab.import")}</Button>
        <Button
          size="sm"
          variant="secondary"
          onClick={() => void handleExport("csv")}
          loading={exporting === "csv"}
          disabled={exporting !== null}
        >{t("vocab.exportCsv")}</Button>
        <Button
          size="sm"
          variant="secondary"
          onClick={() => void handleExport("json")}
          loading={exporting === "json"}
          disabled={exporting !== null}
        >{t("vocab.exportJson")}</Button>
        <span className="action-hint">
          CSV columns: term, category, enabled. JSON: array of {"{ term, category, enabled }"}.
          Imports merge by term (case-insensitive).
        </span>
      </div>

      <div className="vocab-form">
        <div className="met-section-title">{form.id ? t("vocab.editTerm") : t("vocab.addTerm")}</div>
        <div className="vocab-form__row">
          <label className="field">
            <span className="field__label">{t("vocab.termLabel")}</span>
            <input
              className="input"
              value={form.term}
              maxLength={80}
              placeholder={t("vocab.termPlaceholder")}
              onChange={(event) => {
                setForm((prev) => ({ ...prev, term: event.target.value }));
                setFormError(null);
              }}
              onKeyDown={(event) => {
                if (event.key === "Enter") void handleSubmit();
              }}
            />
          </label>
          <label className="field">
            <span className="field__label">{t("vocab.categoryLabel")}</span>
            <select
              className="select"
              value={form.category}
              onChange={(event) =>
                setForm((prev) => ({
                  ...prev,
                  category: event.target.value as VocabularyCategory,
                }))
              }
            >
              {CATEGORY_FALLBACK.map((category) => (
                <option key={category.id} value={category.id}>
                  {t(`vocab.category.${category.id}`, { defaultValue: category.label })}
                </option>
              ))}
            </select>
          </label>
          <div className="vocab-form__enabled">
            <Toggle
              label={t("common.enabled")}
              checked={form.enabled}
              onChange={(enabled) => setForm((prev) => ({ ...prev, enabled }))}
            />
          </div>
          <div className="vocab-form__actions">
            <Button
              variant="primary"
              size="sm"
              onClick={() => void handleSubmit()}
              loading={savingTerm}
            >
              {form.id ? t("vocab.saveTerm") : t("vocab.addButton")}
            </Button>
            {form.id && (
              <Button
                variant="ghost"
                size="sm"
                onClick={() => {
                  setForm(EMPTY_FORM);
                  setFormError(null);
                }}
              >{t("common.cancel")}</Button>
            )}
          </div>
        </div>
        {formError && (
          <div className="notice notice--danger compact-notice" role="alert">
            <Icon name="alert" size={15} />
            <span>{formError}</span>
          </div>
        )}
      </div>

      <div className="settings-divider" />
      <div className="met-section-title">
        Terms {data ? `(${data.total} shown)` : ""}
        {loading && <span className="action-hint">{t("vocab.loadingSuffix")}</span>}
      </div>

      {error && (
        <div className="notice notice--danger compact-notice" role="alert">
          <Icon name="alert" size={15} />
          <span>{error}</span>
        </div>
      )}

      {!loading && entries.length === 0 && (
        <div className="vocab-empty">
          <Icon name="spark" size={18} />
          <p>
            {data && data.total > 0
              ? t("vocab.emptyFiltered")
              : t("vocab.empty")}
          </p>
        </div>
      )}

      <div className="vocab-list">
        {entries.map((entry) => (
          <div
            className={`vocab-row${entry.enabled ? "" : " vocab-row--disabled"}`}
            key={entry.id}
          >
            <button
              type="button"
              role="switch"
              aria-checked={entry.enabled}
              aria-label={`${entry.enabled ? "Disable" : "Enable"} ${entry.term}`}
              className={`toggle${entry.enabled ? " toggle--on" : ""}`}
              disabled={busyId === entry.id}
              onClick={() => void handleToggle(entry)}
            >
              <span className="toggle__thumb" />
            </button>
            <div className="vocab-row__main">
              <div className="vocab-row__term">{entry.term}</div>
              <div className="vocab-row__meta">
                <StatusPill tone="muted" dot={false}>
                  {categoryLabel(entry.category)}
                </StatusPill>
                <span>{entry.enabled ? "Enabled" : "Disabled"}</span>
              </div>
            </div>
            <div className="vocab-row__actions">
              {confirmDeleteId === entry.id ? (
                <>
                  <Button
                    size="sm"
                    variant="danger"
                    loading={busyId === entry.id}
                    onClick={() => void handleDelete(entry.id)}
                  >{t("transcriptViewer.confirmDelete")}</Button>
                  <Button size="sm" variant="ghost" onClick={() => setConfirmDeleteId(null)}>{t("common.cancel")}</Button>
                </>
              ) : (
                <>
                  <Button
                    size="sm"
                    variant="secondary"
                    onClick={() => {
                      setForm({
                        id: entry.id,
                        term: entry.term,
                        category: entry.category,
                        enabled: entry.enabled,
                      });
                      setFormError(null);
                      setNotice(null);
                    }}
                  >{t("common.edit")}</Button>
                  <Button
                    size="sm"
                    variant="ghost"
                    onClick={() => setConfirmDeleteId(entry.id)}
                  >{t("common.delete")}</Button>
                </>
              )}
            </div>
          </div>
        ))}
      </div>
    </SectionCard>
  );
}
