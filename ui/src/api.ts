import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useEffect, useRef } from "react";
import type { Style } from "./wave";

export type TextMode = "raw" | "clean" | "smart";
export type DictEntry = { term: string; heard: string };

export type Settings = {
  onboarded: boolean;
  uiLang: "ar" | "en";
  theme: "dark" | "light";
  palette: string;
  accent: string;
  wave: Style;
  hotkey: string;
  openHotkey: string;
  modeHotkey: string;
  cancelKey: string;
  submitKey: string;
  captureKeys: boolean;
  hotkeyMode: "enter" | "smart" | "toggle" | "hold";
  microphone: string;
  micGain: number;
  language: "ar" | "en" | "auto";
  textMode: TextMode;
  dictionary: DictEntry[];
  trailingSpace: boolean;
  insertMethod: "auto" | "type" | "paste";
  liveInsert: boolean;
  livePreview: boolean;
  model: string;
  batteryModel: string;
  device: string;
  threads: number;
  unloadMinutes: number;
  batterySaver: boolean;
  history: boolean;
  historyDays: number;
  widgetStyle: "full" | "compact";
  widgetPos: [number, number] | null;
};

export type Engine =
  | { state: "unloaded" }
  | { state: "loading"; model: string; device: string }
  | { state: "ready"; model: string; device: string; loadMs: number }
  | { state: "failed"; error: string };

export type Power = { onBattery: boolean; hasBattery: boolean; percent: number; saver: boolean };
export type Stats = { audioMs: number; latencyMs: number; busyMs: number; model: string; device: string };
export type Phase = "idle" | "listening" | "processing";
export type Colors = Record<"ground" | "raise" | "field" | "ink" | "dim" | "accent" | "second" | "onAccent" | "bad", string>;
export type Boot = {
  settings: Settings; engine: Engine; power: Power; conflicts: string[]; last: Stats | null;
  recording: boolean; autostart: boolean; version: string; colors: Colors; palettes: [id: string, accent: string, second: string][];
  saved: Saved;
};
export type Mic = { name: string; isDefault: boolean };
export type Model = {
  id: string; name: string; tier: "performance" | "balanced" | "accuracy" | "alternative" | "custom"; quant: string;
  license: string; licenseUrl: string; repo: string; wer: number | null; memoryMb: number; bytes: number;
  source: string | null; downloading: boolean; partial: number;
};
export type Device = { id: string; name: string; totalMb: number; freeMb: number; integrated: boolean };
export type ModelList = { rows: Model[]; active: string | null; devices: Device[]; totalRamMb: number };
export type Progress = {
  id: string; done: number; total: number; speed: number;
  status: "running" | "done" | "paused" | "cancelled" | "network" | "disk" | "corrupt";
};
export type Entry = { id: number; text: string; app: string; audioMs: number; latencyMs: number; model: string };
export type Saved = { words: number; chars: number; audioMs: number; typingMs: number; savedMs: number; sessions: number };
export type Usage = { cpu: number; ramMb: number; gpu: number; vramMb: number };
export type Live = { app: Usage; engine: Usage; power: Power };
export type Bench = {
  model: string; device: string; loadMs: number; firstMs: number; shortMs: number; longMs: number;
  audioShortMs: number; audioLongMs: number;
};
export type Privacy = {
  dataDir: string; modelsDir: string; historyFile: string; historyCount: number; historyBytes: number; downloadsActive: number;
};

export const api = {
  boot: () => invoke<Boot>("boot"),
  saveSettings: (settings: Settings) => invoke<string[]>("save_settings", { settings }),
  colors: (theme: string, palette: string, accent: string) => invoke<Colors>("colors", { theme, palette, accent }),
  widgetDemo: () => invoke("widget_demo"),
  captureShortcut: (on: boolean) => invoke("capture_shortcut", { on }),
  microphones: () => invoke<Mic[]>("microphones"),
  micTest: (name: string, gain: number) => invoke<string>("mic_test", { name, gain }),
  models: () => invoke<ModelList>("models"),
  downloadModel: (id: string) => invoke("download_model", { id }),
  pauseDownload: (id: string) => invoke("pause_download", { id }),
  cancelDownload: (id: string) => invoke("cancel_download", { id }),
  deleteModel: (id: string) => invoke("delete_model", { id }),
  history: (query: string, limit: number) => invoke<Entry[]>("history", { query, limit }),
  saved: () => invoke<Saved>("saved"),
  deleteHistory: (id: number | null) => invoke("delete_history", { id }),
  copyText: (text: string) => invoke<boolean>("copy_text", { text }),
  usage: () => invoke<Live>("usage"),
  benchmark: () => invoke<Bench>("benchmark"),
  unloadEngine: () => invoke("unload_engine"),
  toggleRecording: () => invoke("toggle_recording"),
  privacy: () => invoke<Privacy>("privacy"),
  openPath: (what: string) => invoke("open_path", { what }),
  setAutostart: (on: boolean) => invoke<boolean>("set_autostart", { on }),
};

/** Subscribes to a backend event for the lifetime of the component. */
export function useEvent<T>(name: string, fn: (payload: T) => void) {
  const ref = useRef(fn);
  ref.current = fn;
  useEffect(() => {
    const off = listen<T>(name, (e) => ref.current(e.payload));
    return () => void off.then((f) => f());
  }, [name]);
}
