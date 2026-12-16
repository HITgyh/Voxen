import { Icon } from "../../components/Icon";
import { SectionCard } from "../../components/SectionCard";
import { StatusPill } from "../../components/StatusPill";
import { formatBytes } from "../../services/format";
import { useAppStore } from "../../stores/AppStore";
import { useTranslation } from "react-i18next";

export function AboutSection() {
  const { t } = useTranslation();
  const { appInfo, environment, storageInfo, backendStatus } = useAppStore();
  if (!appInfo) return null;
  const gpu = environment?.gpus[0];
  return (
    <SectionCard
      eyebrow={t("settings.section.about")}
      title={t("settings.about.title")}
      subtitle={t("settings.about.subtitle")}
    >
      <div className="about-hero">
        <div>
          <div className="about-hero__name">{appInfo.name}</div>
          <div className="about-hero__tagline">{appInfo.tagline}</div>
          <div className="about-hero__meta">
            Version {appInfo.version} · {appInfo.platform} · {appInfo.phase}
          </div>
        </div>
        <StatusPill tone="good">{t("navigation.localOnly")}</StatusPill>
      </div>

      <div className="source-detail">
        <div className="source-detail__row">
          <span>{t("navigation.transcription.eyebrow")}</span>
          <strong>
            Nemotron Streaming EN 0.6B (Q8_0) via NeMo-Speech.cpp, Silero VAD v5
          </strong>
        </div>
        <div className="source-detail__row">
          <span>{t("settings.about.audioCapture")}</span>
          <strong>Windows WASAPI process loopback (selected application process tree only)</strong>
        </div>
        <div className="source-detail__row">
          <span>{t("settings.about.backend")}</span>
          <strong>
            {backendStatus?.effective?.toUpperCase() ?? "CPU"}
            {gpu ? ` · ${gpu.name} · ${Math.round(gpu.memoryBytes / 1024 ** 3)} GB` : ""}
          </strong>
        </div>
        <div className="source-detail__row">
          <span>{t("settings.about.cpuMemory")}</span>
          <strong>
            {environment
              ? `${environment.cpu.brand} · ${environment.cpu.logicalCores} threads · ${Math.round(
                  environment.totalMemoryBytes / 1024 ** 3,
                )} GB RAM`
              : "Probing…"}
          </strong>
        </div>
        <div className="source-detail__row">
          <span>{t("settings.about.settingsDir")}</span>
          <strong className="mono">{appInfo.configDir}</strong>
        </div>
        <div className="source-detail__row">
          <span>{t("settings.storage.dataDir")}</span>
          <strong className="mono">{appInfo.dataDir}</strong>
        </div>
        <div className="source-detail__row">
          <span>{t("settings.about.localDb")}</span>
          <strong className="mono">
            {storageInfo
              ? `SQLite schema v${storageInfo.schemaVersion} · ${formatBytes(storageInfo.fileSizeBytes)} · ${
                  storageInfo.ftsEnabled ? "FTS5 search" : "LIKE search fallback"
                }`
              : appInfo.databasePath}
          </strong>
        </div>
      </div>

      <div className="notice notice--soft">
        <Icon name="shield" size={15} />
        <span>{t("settings.about.notice")}</span>
      </div>
    </SectionCard>
  );
}
