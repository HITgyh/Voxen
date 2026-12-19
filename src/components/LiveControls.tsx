import { useTranslation } from "react-i18next";
import type { CaptureMetrics } from "../services/tauri";
import { meterValue } from "../services/liveControls";

export function InputMeter({ metrics }: { metrics: CaptureMetrics | null }) {
  const { t } = useTranslation();
  const { percent, label } = meterValue(metrics);
  return <span className="input-meter">
    <meter aria-label={t("lite.input")} min={0} max={100} value={percent} />
    {t("lite." + label)}
  </span>;
}

export function SilenceDelay({ value, disabled, onChange }: {
  value: number; disabled?: boolean; onChange: (seconds: number) => void;
}) {
  const { t } = useTranslation();
  return <label className="lite-line silence-delay">{t("lite.timeout")}
    <select value={value} disabled={disabled} onChange={e => onChange(Number(e.target.value))}>
      {[0, 2, 3, 5, 10].map(count => <option key={count} value={count}>
        {count ? t("lite.seconds", { count }) : t("lite.never")}
      </option>)}
    </select>
  </label>;
}

const styles = {
  movie: {fontSize:24, backgroundOpacity:.6, maxLines:4, showPrevious:false},
  video: {fontSize:18, backgroundOpacity:.72, maxLines:5, showPrevious:true},
  game: {fontSize:16, backgroundOpacity:.45, maxLines:3, showPrevious:false},
  presentation: {fontSize:36, backgroundOpacity:.94, maxLines:4, showPrevious:false},
  study: {fontSize:21, backgroundOpacity:.85, maxLines:6, showPrevious:true},
  minimal: {fontSize:18, backgroundOpacity:0, maxLines:3, showPrevious:false},
};
export function CaptionPreset({ onApply, disabled }: {
  onApply: (patch: typeof styles[keyof typeof styles]) => void;
  disabled?: boolean;
}) {
  const { t } = useTranslation();
  return <label className="lite-line silence-delay">{t("lite.style")}
    <select value="" disabled={disabled} onChange={e => onApply(styles[e.target.value as keyof typeof styles])}>
      <option value="" disabled>{t("lite.apply")}</option>
      {Object.keys(styles).map(key => <option key={key} value={key}>{t("lite." + key)}</option>)}
    </select>
  </label>;
}
