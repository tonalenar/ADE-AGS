/** Sessões locais de quadros visuais (`src-tauri/src/screen_recording.rs`). */
import { invoke } from "@tauri-apps/api/core";

export type RecordingSurface = "ios" | "android" | "browser";

export interface ScreenRecordingStatus {
  id: string;
  surface: string;
  target: string;
  intervalMs: number;
  startedAt: string;
  elapsedMs: number;
  frames: number;
  bytes: number;
  state: "recording" | "complete";
  manifestPath: string;
  error: string | null;
}

export const screenRecordingStatus = () => invoke<ScreenRecordingStatus | null>("screen_recording_status");
export const screenRecordingStart = (surface: RecordingSurface, target: string, intervalMs = 500) =>
  invoke<ScreenRecordingStatus>("screen_recording_start", { surface, target, intervalMs });
export const screenRecordingStop = (id?: string) => invoke<ScreenRecordingStatus>("screen_recording_stop", { id: id ?? null });
export const screenRecordingAppendBrowserFrame = (id: string, path: string) =>
  invoke<ScreenRecordingStatus>("screen_recording_append_browser_frame", { id, path });

