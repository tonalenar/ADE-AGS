import { create } from "zustand";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

import { screenRecordingStatus, type ScreenRecordingStatus } from "./ipc";

interface State {
  active: ScreenRecordingStatus | null;
  setActive: (active: ScreenRecordingStatus | null) => void;
}

export const useScreenRecordingStore = create<State>((set) => ({
  active: null,
  setActive: (active) => set({ active }),
}));

let listening: Promise<UnlistenFn> | null = null;

/** Escuta início/fim e atualizações do gravador sem polling de estado. */
export async function ensureScreenRecordingEvents(): Promise<void> {
  if (!listening) {
    listening = listen<ScreenRecordingStatus | null>("screen-recording-update", (event) => {
      useScreenRecordingStore.getState().setActive(event.payload);
    });
  }
  await listening;
  try {
    const current = await screenRecordingStatus();
    useScreenRecordingStore.getState().setActive(current);
  } catch {
    // A store pode ser usada em testes e em previews sem o backend Tauri.
  }
}

