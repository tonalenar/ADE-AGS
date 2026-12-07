import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";

import { AlertaToast } from "@/shared/ui/alerts";

import { screenRecordingStart, screenRecordingStop, type RecordingSurface } from "./ipc";
import { ensureScreenRecordingEvents, useScreenRecordingStore } from "./store";

const iconClass = "h-[15px] w-[15px]";

/** Botão compacto de gravação local para uma superfície visual da ADE. */
export function RecordingButton({ surface, target, disabled = false, dark = false, titlePrefix }: {
  surface: RecordingSurface;
  target: string;
  disabled?: boolean;
  dark?: boolean;
  titlePrefix?: string;
}) {
  const { t } = useTranslation();
  const active = useScreenRecordingStore((state) => state.active);
  const [pending, setPending] = useState(false);
  const current = active?.surface === surface && active.target === target;
  const busy = !!active && !current;

  useEffect(() => { void ensureScreenRecordingEvents(); }, []);

  const act = async () => {
    if (pending || !target || (disabled && !current) || busy) return;
    setPending(true);
    try {
      if (current && active) {
        const result = await screenRecordingStop(active.id);
        useScreenRecordingStore.getState().setActive(null);
        void AlertaToast(titlePrefix ?? t("screenRecording.title"), t("screenRecording.saved", { count: result.frames, path: result.manifestPath }), "success", 6000);
      } else {
        const result = await screenRecordingStart(surface, target);
        useScreenRecordingStore.getState().setActive(result);
      }
    } catch (error) {
      void AlertaToast(titlePrefix ?? t("screenRecording.title"), String(error), "error", 6000);
    } finally {
      setPending(false);
    }
  };

  const tooltip = current && active
    ? t("screenRecording.active", { frames: active.frames, seconds: Math.floor(active.elapsedMs / 1000) })
    : busy ? t("screenRecording.otherActive") : t("screenRecording.start");
  const color = dark
    ? "text-white/75 hover:text-white hover:bg-white/12"
    : "text-gray-600 dark:text-white/70 hover:bg-gray-200 dark:hover:bg-white/10 hover:text-gray-900 dark:hover:text-white";

  return (
    <button type="button" className={`nodrag cc-t relative inline-flex h-7 min-w-7 items-center justify-center rounded-full px-1.5 disabled:pointer-events-none disabled:opacity-35 ${color}`}
      disabled={(disabled && !current) || !target || pending || busy} title={tooltip} aria-label={tooltip} aria-pressed={current} onClick={() => void act()}>
      {current ? (
        <>
          <svg viewBox="0 0 24 24" fill="currentColor" className={`${iconClass} text-red-500`} aria-hidden><rect x="6" y="6" width="12" height="12" rx="2" /></svg>
          <span aria-hidden className="absolute -right-0.5 -top-0.5 h-2 w-2 rounded-full bg-red-500 ring-2 ring-white dark:ring-surface-raised" />
        </>
      ) : (
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round" className={iconClass} aria-hidden>
          <circle cx="12" cy="12" r="8" /><circle cx="12" cy="12" r="3.5" fill="currentColor" />
        </svg>
      )}
    </button>
  );
}

