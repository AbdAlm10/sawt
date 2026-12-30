import "@fontsource-variable/readex-pro";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { useCallback, useEffect, useMemo, useState } from "react";
import { createRoot } from "react-dom/client";
import { api, useEvent, type Boot, type Colors, type Engine, type Phase, type Saved, type Settings, type Stats } from "./api";
import { Dictionary, History } from "./lists";
import { Home, Welcome } from "./home";
import { Lang, translator } from "./i18n";
import { Models } from "./models";
import { SettingsPage } from "./settings";
import type { Page } from "./ui";

const PAGES: Page[] = ["home", "history", "models", "dictionary", "settings"];

export type Shell = {
  boot: Boot;
  settings: Settings;
  change: (patch: Partial<Settings>) => void;
  engine: Engine;
  phase: Phase;
  last: Stats | null;
  saved: Saved;
  conflicts: string[];
  go: (p: Page) => void;
  /** Changes whenever the theme does, so canvases know to redraw. */
  colors: string;
};

function paint(c: Colors, theme: string) {
  const root = document.documentElement;
  root.style.colorScheme = theme;
  for (const [k, v] of Object.entries(c)) root.style.setProperty(`--${k.replace("onAccent", "on-accent")}`, v);
}

function App() {
  const [boot, setBoot] = useState<Boot>();
  const [settings, setSettings] = useState<Settings>();
  const [engine, setEngine] = useState<Engine>({ state: "unloaded" });
  const [phase, setPhase] = useState<Phase>("idle");
  const [last, setLast] = useState<Stats | null>(null);
  const [saved, setSaved] = useState<Saved>({ words: 0, chars: 0, audioMs: 0, typingMs: 0, savedMs: 0, sessions: 0 });
  const [conflicts, setConflicts] = useState<string[]>([]);
  const [colors, setColors] = useState<Colors>();
  const [page, go] = useState<Page>("home");

  useEffect(() => {
    void api.boot().then((b) => {
      paint(b.colors, b.settings.theme);
      setColors(b.colors);
      setBoot(b);
      setSettings(b.settings);
      setEngine(b.engine);
      setLast(b.last);
      setSaved(b.saved);
      setConflicts(b.conflicts);
      setPhase(b.recording ? "listening" : "idle");
    });
  }, []);
  useEvent<Engine>("engine", setEngine);
  useEvent<Phase>("phase", setPhase);
  useEvent<Stats>("stats", setLast);
  useEvent<Saved>("saved", setSaved);
  useEvent<string[]>("conflicts", setConflicts);
  useEvent<Settings>("settings", setSettings);

  const change = useCallback((patch: Partial<Settings>) => {
    setSettings((s) => {
      if (!s) return s;
      const next = { ...s, ...patch };
      void api.saveSettings(next).then(setConflicts);
      return next;
    });
  }, []);

  const lang = settings?.uiLang ?? "ar";
  const theme = settings?.theme ?? "dark";
  const { palette, accent } = settings ?? {};
  useEffect(() => {
    Object.assign(document.documentElement, { lang, dir: lang === "ar" ? "rtl" : "ltr" });
  }, [lang]);
  // The backend derives every colour from the theme, so the window and the widget always agree.
  useEffect(() => {
    if (palette === undefined || accent === undefined) return;
    let current = true;
    void api.colors(theme, palette, accent).then((c) => {
      if (!current) return;
      paint(c, theme);
      setColors(c);
    });
    return () => { current = false; };
  }, [theme, palette, accent]);
  const t = useMemo(() => translator(lang), [lang]);
  if (!boot || !settings) return null;

  const shell: Shell = { boot, settings, change, engine, phase, last, saved, conflicts, go, colors: colors?.accent ?? "" };
  const win = getCurrentWindow();
  return (
    <Lang.Provider value={t}>
      <header className="bar" data-tauri-drag-region>
        <span className="mark" data-tauri-drag-region>صـــوت</span>
        <span className={`state ${phase}`} role="status">
          <i />
          {phase === "idle" ? t(engine.state === "loading" ? "engineLoading" : engine.state === "ready" ? "engineReady" : engine.state === "failed" ? "engineFailed" : "idle") : t(phase)}
        </span>
        <div className="win" dir="ltr">
          <button type="button" aria-label={t("minimize")} onClick={() => void win.minimize()}><svg viewBox="0 0 10 10"><path d="M0 5h10" /></svg></button>
          <button type="button" aria-label={t("maximize")} onClick={() => void win.toggleMaximize()}><svg viewBox="0 0 10 10"><path d="M.5.5h9v9h-9z" /></svg></button>
          <button type="button" aria-label={t("close")} className="x" onClick={() => void win.close()}><svg viewBox="0 0 10 10"><path d="M0 0l10 10M10 0L0 10" /></svg></button>
        </div>
      </header>
      {settings.onboarded ? (
        <div className="body">
          <nav>
            {PAGES.map((p) => (
              <button key={p} type="button" aria-current={p === page ? "page" : undefined} onClick={() => go(p)}>{t(p)}</button>
            ))}
          </nav>
          <main key={page}>
            {page === "home" && <Home {...shell} />}
            {page === "history" && <History {...shell} />}
            {page === "models" && <Models {...shell} />}
            {page === "dictionary" && <Dictionary {...shell} />}
            {page === "settings" && <SettingsPage {...shell} />}
          </main>
        </div>
      ) : (
        <Welcome {...shell} />
      )}
    </Lang.Provider>
  );
}

createRoot(document.getElementById("root")!).render(<App />);
