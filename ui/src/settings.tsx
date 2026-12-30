import { useEffect, useRef, useState, type ReactNode } from "react";
import { api, type Bench, type Live, type ModelList, type Privacy, type Usage } from "./api";
import { useT, type Key } from "./i18n";
import type { Shell } from "./main";
import { STYLES, Wave } from "./wave";
import { Choices, MicPicker, Row, Select, Shortcut, Sure, Switch, bytes } from "./ui";

const SECTIONS = ["sGeneral", "sAudio", "sShortcuts", "sText", "sPerf", "sLook", "sPrivacy", "sAbout"] as const satisfies Key[];

function Section({ id, children }: { id: (typeof SECTIONS)[number]; children: ReactNode }) {
  const t = useT();
  return <section id={id} className="group"><h2>{t(id)}</h2>{children}</section>;
}

/** Polls once a second, and only while this part of the page is really visible. */
function LiveUsage() {
  const t = useT();
  const [live, setLive] = useState<Live>();
  const box = useRef<HTMLTableElement>(null);
  useEffect(() => {
    let visible = false;
    const seen = new IntersectionObserver(([e]) => { visible = !!e?.isIntersecting; });
    if (box.current) seen.observe(box.current);
    const tick = () => { if (visible && !document.hidden) void api.usage().then(setLive); };
    const id = setInterval(tick, 1000);
    return () => { clearInterval(id); seen.disconnect(); };
  }, []);
  const row = (name: Key, u?: Usage) => (
    <tr>
      <th scope="row">{t(name)}</th>
      {u && u.ramMb > 0 ? (
        <>
          <td>{u.cpu.toFixed(1)}%</td><td>{Math.round(u.ramMb)} MB</td><td>{u.gpu.toFixed(0)}%</td><td>{Math.round(u.vramMb)} MB</td>
        </>
      ) : <td colSpan={4}>{live ? t("off") : "…"}</td>}
    </tr>
  );
  return (
    <table className="usage" ref={box}>
      <caption>{t("liveUsage")}{live?.power.hasBattery && <span className="note"> <bdi>{live.power.percent}%</bdi></span>}</caption>
      <thead><tr><td /><th>{t("cpu")}</th><th>{t("ram")}</th><th>{t("gpu")}</th><th>{t("vram")}</th></tr></thead>
      <tbody>{row("app", live?.app)}{row("engine", live?.engine)}</tbody>
    </table>
  );
}

function Benchmark() {
  const t = useT();
  const [run, setRun] = useState<Bench | "busy" | { error: string }>();
  const go = () => {
    setRun("busy");
    api.benchmark().then(setRun, (e: unknown) => setRun({ error: String(e) }));
  };
  const s = (ms: number) => (ms >= 1000 ? `${(ms / 1000).toFixed(2)} s` : `${ms} ms`);
  const speed = (audio: number, ms: number) => (audio > ms ? t("faster", { x: Math.round(audio / Math.max(ms, 1)) }) : t("slower"));
  return (
    <>
      <Row label={t("bench")} note={run && typeof run === "object" && "device" in run ? <bdi>{run.model}, {run.device}</bdi> : undefined}>
        <button type="button" className="button" disabled={run === "busy"} onClick={go}>{t(run === "busy" ? "running" : "runBench")}</button>
      </Row>
      {run && typeof run === "object" && ("error" in run ? <p className="note bad">{run.error}</p> : (
        <dl className="bench">
          <div><dt>{t("bLoad")}</dt><dd>{s(run.loadMs)}</dd></div>
          <div><dt>{t("bFirst")}</dt><dd>{s(run.firstMs)}</dd></div>
          <div><dt>{t("bShort", { s: Math.round(run.audioShortMs / 1000) })}</dt><dd>{s(run.shortMs)} <span className="note">{speed(run.audioShortMs, run.shortMs)}</span></dd></div>
          <div><dt>{t("bLong", { s: Math.round(run.audioLongMs / 1000) })}</dt><dd>{s(run.longMs)} <span className="note">{speed(run.audioLongMs, run.longMs)}</span></dd></div>
        </dl>
      ))}
    </>
  );
}

/** Presets plus one colour of your own. Saving waits until the picker rests. */
function Palettes({ settings: s, change, boot }: Shell) {
  const t = useT();
  const [own, setOwn] = useState(s.accent);
  useEffect(() => {
    if (own === s.accent) return;
    const id = setTimeout(() => change({ palette: "custom", accent: own }), 120);
    return () => clearTimeout(id);
  }, [own, s.accent, change]);
  return (
    <div className="palettes" role="radiogroup" aria-label={t("palette")}>
      {boot.palettes.map(([id, a, b]) => (
        <button key={id} type="button" role="radio" aria-checked={s.palette === id} className="swatch" onClick={() => change({ palette: id })}>
          <i style={{ background: `linear-gradient(135deg, ${a} 50%, ${b} 50%)` }} />
          {t(id as Key)}
        </button>
      ))}
      <label className="swatch" data-on={s.palette === "custom"}>
        <i style={{ background: own }}><input type="color" value={own} aria-label={t("customPick")} onChange={(e) => setOwn(e.target.value)} onClick={() => s.palette !== "custom" && change({ palette: "custom" })} /></i>
        {t("custom")}
      </label>
    </div>
  );
}

function Waves({ settings: s, change, colors }: Shell) {
  const t = useT();
  return (
    <div className="waves" role="radiogroup" aria-label={t("waveShape")}>
      {STYLES.map((id) => (
        <button key={id} type="button" role="radio" aria-checked={s.wave === id} className="wave" onClick={() => change({ wave: id })}>
          <Wave style={id} colors={colors} />
          <span>{t(id)}</span>
        </button>
      ))}
    </div>
  );
}

export function SettingsPage(shell: Shell) {
  const { settings: s, change, conflicts, boot, engine } = shell;
  const t = useT();
  const [models, setModels] = useState<ModelList>();
  const [privacy, setPrivacy] = useState<Privacy>();
  const [auto, setAuto] = useState(boot.autostart);
  const [gain, setGain] = useState(s.micGain);
  const loadPrivacy = () => void api.privacy().then(setPrivacy);
  useEffect(() => { void api.models().then(setModels); loadPrivacy(); }, []);
  const installed = models?.rows.filter((m) => m.source) ?? [];
  const canLive = s.hotkeyMode === "toggle" || s.hotkeyMode === "enter";
  const cores = navigator.hardwareConcurrency;
  return (
    <div className="settings">
      <aside>
        {SECTIONS.map((k) => <button key={k} type="button" onClick={() => document.getElementById(k)?.scrollIntoView({ behavior: matchMedia("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth" })}>{t(k)}</button>)}
      </aside>
      <div className="groups">
        <Section id="sGeneral">
          <Row label={t("uiLang")}><Select label={t("uiLang")} value={s.uiLang} set={(uiLang) => change({ uiLang })} options={[["ar", "العربية"], ["en", "English"]]} /></Row>
          <Row label={t("autostart")} note={t("autostartNote")}><Switch label={t("autostart")} on={auto} set={(v) => void api.setAutostart(v).then(setAuto)} /></Row>
        </Section>

        <Section id="sAudio">
          <Row label={t("mic")} stack><MicPicker name={s.microphone} gain={s.micGain} wave={s.wave} set={(microphone) => change({ microphone })} ar={s.uiLang === "ar"} /></Row>
          <Row label={t("micGain")}>
            <input type="range" min={0.5} max={4} step={0.1} value={gain} aria-label={t("micGain")} onChange={(e) => setGain(+e.target.value)} onPointerUp={() => change({ micGain: gain })} onKeyUp={() => change({ micGain: gain })} />
            <output>×{gain.toFixed(1)}</output>
          </Row>
        </Section>

        <Section id="sShortcuts">
          <Row label={t("hotkey")}><Shortcut label={t("hotkey")} required value={s.hotkey} set={(hotkey) => change({ hotkey })} conflict={conflicts.includes("hotkey")} /></Row>
          <Row label={t("hotkeyMode")}><Select label={t("hotkeyMode")} value={s.hotkeyMode} set={(hotkeyMode) => change({ hotkeyMode })} options={[["enter", t("modeEnter")], ["smart", t("modeSmart")], ["toggle", t("modeToggle")], ["hold", t("modeHold")]]} /></Row>
          <Row label={t("submitKey")} note={t("submitNote")}><Shortcut free label={t("submitKey")} value={s.submitKey} set={(submitKey) => change({ submitKey })} conflict={conflicts.includes("submitKey")} /></Row>
          <Row label={t("cancelKey")} note={t("cancelNote")}><Shortcut free label={t("cancelKey")} value={s.cancelKey} set={(cancelKey) => change({ cancelKey })} conflict={conflicts.includes("cancelKey")} /></Row>
          <Row label={t("captureKeys")} note={t("captureKeysNote")}><Switch label={t("captureKeys")} on={s.captureKeys} set={(captureKeys) => change({ captureKeys })} /></Row>
          <Row label={t("openHotkey")}><Shortcut label={t("openHotkey")} value={s.openHotkey} set={(openHotkey) => change({ openHotkey })} conflict={conflicts.includes("openHotkey")} /></Row>
          <Row label={t("modeHotkey")}><Shortcut label={t("modeHotkey")} value={s.modeHotkey} set={(modeHotkey) => change({ modeHotkey })} conflict={conflicts.includes("modeHotkey")} /></Row>
        </Section>

        <Section id="sText">
          <Row label={t("language")} note={t("langNote")}><Select label={t("language")} value={s.language} set={(language) => change({ language })} options={[["auto", t("langAuto")], ["ar", t("langAr")], ["en", t("langEn")]]} /></Row>
          <Row label={t("textMode")} stack>
            <Choices label={t("textMode")} value={s.textMode} set={(textMode) => change({ textMode })} options={[{ v: "raw", label: t("raw"), note: t("rawNote") }, { v: "clean", label: t("clean"), note: t("cleanNote") }, { v: "smart", label: t("smart"), note: t("smartNote") }]} />
          </Row>
          <Row label={t("livePreview")} note={t("livePreviewNote")}><Switch label={t("livePreview")} on={s.livePreview} set={(livePreview) => change({ livePreview })} /></Row>
          <Row label={t("liveInsert")} note={t("liveInsertNote")}><Switch label={t("liveInsert")} on={s.liveInsert && canLive} disabled={!canLive} set={(liveInsert) => change({ liveInsert })} /></Row>
          <Row label={t("insertMethod")}><Select label={t("insertMethod")} value={s.insertMethod} set={(insertMethod) => change({ insertMethod })} options={[["auto", t("insAuto")], ["type", t("insType")], ["paste", t("insPaste")]]} /></Row>
          <Row label={t("trailing")}><Switch label={t("trailing")} on={s.trailingSpace} set={(trailingSpace) => change({ trailingSpace })} /></Row>
        </Section>

        <Section id="sPerf">
          <Row label={t("engineDevice")}><Select label={t("engineDevice")} value={s.device} set={(device) => change({ device })} options={[["auto", t("devAuto")], ...(models?.devices ?? []).map((d): [string, string] => [d.id, d.name]), ["cpu", t("devCpu")]]} /></Row>
          <Row label={t("threads")}><Select label={t("threads")} value={s.threads} set={(threads) => change({ threads })} options={[[0, t("auto")], ...[1, 2, 4, 6, 8, 12, 16].filter((n) => n <= cores).map((n): [number, string] => [n, String(n)])]} /></Row>
          <Row label={t("unload")}>
            {engine.state === "ready" && <button type="button" className="quiet" onClick={() => void api.unloadEngine()}>{t("unloadNow")}</button>}
            <Select label={t("unload")} value={s.unloadMinutes} set={(unloadMinutes) => change({ unloadMinutes })} options={[[0, t("unAuto")], ...[1, 3, 5, 15].map((n): [number, string] => [n, t("unMin", { n })]), [-1, t("unNever")]]} />
          </Row>
          <Row label={t("batterySaver")} note={t("batterySaverNote")}><Switch label={t("batterySaver")} on={s.batterySaver} set={(batterySaver) => change({ batterySaver })} /></Row>
          {s.batterySaver && installed.length > 1 && <Row label={t("batteryModel")}><Select label={t("batteryModel")} value={s.batteryModel} set={(batteryModel) => change({ batteryModel })} options={[["", t("sameModel")], ...installed.map((m): [string, string] => [m.id, m.name])]} /></Row>}
          <LiveUsage />
          <Benchmark />
        </Section>

        <Section id="sLook">
          <Row label={t("theme")}><Select label={t("theme")} value={s.theme} set={(theme) => change({ theme })} options={[["dark", t("dark")], ["light", t("light")]]} /></Row>
          <Row label={t("palette")} stack><Palettes {...shell} /></Row>
          <Row label={t("waveShape")} stack><Waves {...shell} /></Row>
          <Row label={t("widget")}>
            {s.widgetPos && <button type="button" className="quiet" onClick={() => change({ widgetPos: null })}>{t("resetPos")}</button>}
            <button type="button" className="button" onClick={() => void api.widgetDemo()}>{t("showWidget")}</button>
            <Select label={t("widget")} value={s.widgetStyle} set={(widgetStyle) => change({ widgetStyle })} options={[["full", t("wFull")], ["compact", t("wCompact")]]} />
          </Row>
        </Section>

        <Section id="sPrivacy">
          <p className="statement"><b>{t("privacyLead")}</b> {t("privacyBody")}</p>
          <Row label={t("keepHistory")} note={privacy && t("entries", { n: privacy.historyCount, b: bytes(privacy.historyBytes) })}>
            {!!privacy?.historyCount && <Sure label={t("deleteAll")} sure={t("sureDeleteAll")} act={() => void api.deleteHistory(null).then(loadPrivacy)} />}
            <Switch label={t("keepHistory")} on={s.history} set={(history) => change({ history })} />
          </Row>
          <Row label={t("keepFor")}><Select label={t("keepFor")} value={s.historyDays} set={(historyDays) => { change({ historyDays }); setTimeout(loadPrivacy, 300); }} options={[...[7, 30, 90, 365].map((n): [number, string] => [n, t("days", { n })]), [0, t("forever")]]} /></Row>
          <Row label={t("modelsAt")} note={<bdi>{privacy?.modelsDir}</bdi>}><button type="button" className="button" onClick={() => void api.openPath("models")}>{t("openFolder")}</button></Row>
          <Row label={t("dataAt")} note={<bdi>{privacy?.dataDir}</bdi>}><button type="button" className="button" onClick={() => void api.openPath("data")}>{t("openFolder")}</button></Row>
          <Row label={t("mic")}><button type="button" className="button" onClick={() => void api.openPath("mic-privacy")}>{t("micPrivacy")}</button></Row>
        </Section>

        <Section id="sAbout">
          <Row label="SAWT صوت" note={t("aboutBody")}><span className="note">{t("version")} <bdi>{boot.version}</bdi></span></Row>
        </Section>
      </div>
    </div>
  );
}
