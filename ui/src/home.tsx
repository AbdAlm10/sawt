import { useEffect, useRef, useState } from "react";
import { api, useEvent, type Entry, type ModelList } from "./api";
import { EntryRow } from "./lists";
import { ModelRow, pick, useDownloads } from "./models";
import { useT, type Key, type T } from "./i18n";
import type { Shell } from "./main";
import { Keys, MicPicker } from "./ui";

const HINT: Record<string, Key> = { enter: "hintEnter", smart: "hintSmart", toggle: "hintToggle", hold: "hintHold" };

function unit(n: number, one: Key, two: Key, few: Key, many: Key, t: T, ar: boolean) {
  if (n === 1) return t(one);
  if (n === 2) return t(two);
  if (!ar || n < 3 || n > 10) return t(many, { n });
  return t(few, { n });
}

/** Turns milliseconds into a short spoken duration: seconds under a minute, then minutes, then hours. */
function spoken(ms: number, t: T, ar: boolean) {
  const sec = Math.max(0, Math.round(ms / 1000));
  if (sec < 60) return unit(sec, "savedOneSec", "savedTwoSec", "savedSecs", "savedSecMany", t, ar);
  const min = Math.round(sec / 60);
  if (min < 60) return unit(min, "savedOneMin", "savedTwoMin", "savedMins", "savedMinMany", t, ar);
  const h = Math.floor(min / 60);
  const m = min % 60;
  const hours = unit(h, "savedOneHour", "savedTwoHour", "savedHours", "savedHourMany", t, ar);
  if (!m) return hours;
  return `${hours} ${t("savedAnd")} ${unit(m, "savedOneMin", "savedTwoMin", "savedMins", "savedMinMany", t, ar)}`;
}

function SavedTime({ saved, ar }: { saved: Shell["saved"]; ar: boolean }) {
  const t = useT();
  const [tick, setTick] = useState(false);
  const prev = useRef(saved.savedMs);
  useEffect(() => {
    if (saved.savedMs === prev.current) return;
    prev.current = saved.savedMs;
    setTick(true);
    const id = setTimeout(() => setTick(false), 700);
    return () => clearTimeout(id);
  }, [saved.savedMs]);
  return (
    <section className={`saved${tick ? " tick" : ""}`} aria-live="polite">
      <p className="saved-label">{t("savedTitle")}</p>
      <p className="saved-value">{spoken(saved.savedMs, t, ar)}</p>
      <p className="note">{saved.sessions ? <>{t("savedNote")} {t("savedWords", { n: saved.words })}</> : t("savedEmpty")}</p>
    </section>
  );
}

/** A real text field: dictation arrives here through the same path as in any other application. */
function TryBox({ autoFocus }: { autoFocus?: boolean }) {
  const t = useT();
  const ref = useRef<HTMLTextAreaElement>(null);
  useEffect(() => { if (autoFocus) ref.current?.focus(); }, [autoFocus]);
  return <textarea ref={ref} className="try" dir="auto" rows={3} spellCheck={false} placeholder={t("tryHere")} aria-label={t("tryHere")} />;
}

export function Home(s: Shell) {
  const t = useT();
  const [recent, setRecent] = useState<Entry[]>([]);
  const [models, setModels] = useState<ModelList>();
  useEffect(() => void api.history("", 4).then(setRecent), []);
  useEffect(() => void api.models().then(setModels), [s.settings.model, s.settings.device]);
  useEvent<Entry>("history", (e) => setRecent((r) => [e, ...r].slice(0, 4)));

  const active = models?.rows.find((m) => m.id === models.active);
  const { engine } = s;
  const status = engine.state === "unloaded" ? t("engineOff") : engine.state === "loading" ? t("engineLoading") : engine.state === "failed" ? engine.error : engine.device;
  return (
    <div className="home">
      <section className="hero">
        <h1>{t("say")}</h1>
        <p className="press">{t("press")} <Keys combo={s.settings.hotkey} /> {t("fromAnywhere")}</p>
        <p className="note">
          {t(HINT[s.settings.hotkeyMode] ?? "hintEnter")}
          {s.settings.hotkeyMode !== "hold" && s.settings.submitKey && <> {t("hintSubmit", { k: s.settings.submitKey })}</>}
          {s.settings.hotkeyMode !== "hold" && s.settings.cancelKey && <> {t("hintCancel", { k: s.settings.cancelKey })}</>}
        </p>
        {s.conflicts.includes("hotkey") && (
          <p className="alert">{t("conflict", { k: s.settings.hotkey })} <button type="button" className="link" onClick={() => s.go("settings")}>{t("settings")}</button></p>
        )}
        <TryBox />
      </section>

      <SavedTime saved={s.saved} ar={s.settings.uiLang === "ar"} />

      <dl className="facts">
        <div>
          <dt>{t("model")}</dt>
          <dd><button type="button" className="link" onClick={() => s.go("models")}>{models ? active?.name ?? t("noModel") : "…"}</button></dd>
        </div>
        <div>
          <dt>{t("device")}</dt>
          <dd className={engine.state === "failed" ? "bad" : undefined}>{status}</dd>
        </div>
        <div>
          <dt>{t("mic")}</dt>
          <dd><button type="button" className="link" onClick={() => s.go("settings")}>{s.settings.microphone || t("defaultMic")}</button></dd>
        </div>
        {s.last && (
          <div>
            <dt>{t("lastRun")}</dt>
            <dd>{t("speech", { a: (s.last.audioMs / 1000).toFixed(1) })}، {t("ready", { l: s.last.latencyMs })}</dd>
          </div>
        )}
      </dl>

      <section>
        <div className="heading">
          <h2>{t("recent")}</h2>
          {recent.length > 0 && <button type="button" className="link" onClick={() => s.go("history")}>{t("seeAll")}</button>}
        </div>
        {recent.length ? recent.map((e) => <EntryRow key={e.id} entry={e} />) : <p className="note">{t(s.settings.history ? "noRecent" : "historyOff")}</p>}
      </section>
    </div>
  );
}

export function Welcome(s: Shell) {
  const t = useT();
  const [step, setStep] = useState(0);
  const dl = useDownloads();
  const { list } = dl;
  const suggested = list && pick(list);
  const ready = list?.rows.some((m) => m.source);
  const finish = () => s.change({ onboarded: true });
  const titles: Key[] = ["step1", "step2", "step3"];
  return (
    <div className="welcome">
      <aside>
        <h1>{t("welcome")}</h1>
        <p className="note">{t("welcomeBody")}</p>
        <ol>
          {titles.map((k, i) => <li key={k} aria-current={i === step ? "step" : undefined} className={i < step ? "done" : undefined}>{t(k)}</li>)}
        </ol>
        <button type="button" className="quiet" onClick={() => s.change({ uiLang: s.settings.uiLang === "ar" ? "en" : "ar" })}>{s.settings.uiLang === "ar" ? "English" : "العربية"}</button>
      </aside>
      <main>
        <h2>{t(titles[step]!)}</h2>
        <p className="note">{t((["step1b", "step2b", "step3b"] as const)[step]!)}</p>
        {step === 0 && <MicPicker name={s.settings.microphone} gain={s.settings.micGain} wave={s.settings.wave} set={(microphone) => s.change({ microphone })} ar={s.settings.uiLang === "ar"} />}
        {step === 1 && list && (
          <>
            {ready && <p className="good">{t("foundModel")}</p>}
            <div className="models">
              {list.rows.filter((m) => m.source || m.id === suggested || m.id === "audar-flash-q4").sort((a, b) => Number(b.id === suggested) - Number(a.id === suggested)).map((m) => (
                <ModelRow key={m.id} m={m} list={list} dl={dl} badge={m.id === suggested ? t("recommended") : undefined} {...s} />
              ))}
            </div>
          </>
        )}
        {step === 2 && (
          <>
            <p className="press">{t("press")} <Keys combo={s.settings.hotkey} /></p>
            {s.conflicts.includes("hotkey") && <p className="alert">{t("conflict", { k: s.settings.hotkey })}</p>}
            <TryBox autoFocus />
          </>
        )}
        <footer>
          {step > 0 && <button type="button" className="quiet" onClick={() => setStep(step - 1)}>{t("back")}</button>}
          {step < 2 && <button type="button" className="button primary" disabled={step === 1 && !ready} onClick={() => setStep(step + 1)}>{t("next")}</button>}
          {step === 1 && !ready && <button type="button" className="quiet" onClick={finish}>{t("skip")}</button>}
          {step === 2 && <button type="button" className="button primary" onClick={finish}>{t("finish")}</button>}
        </footer>
      </main>
    </div>
  );
}
