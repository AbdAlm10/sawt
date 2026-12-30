import { useEffect, useId, useRef, useState, type ReactNode } from "react";
import { api, useEvent, type Mic } from "./api";
import { useT, type Key } from "./i18n";
import { Wave, type Style } from "./wave";

export function Row(p: { label: ReactNode; note?: ReactNode; children?: ReactNode; stack?: boolean }) {
  return (
    <div className={p.stack ? "row stack" : "row"}>
      <div className="row-text">
        <span className="row-label">{p.label}</span>
        {p.note && <span className="note">{p.note}</span>}
      </div>
      {p.children && <div className="row-control">{p.children}</div>}
    </div>
  );
}

export function Switch(p: { on: boolean; set: (v: boolean) => void; label: string; disabled?: boolean }) {
  return (
    <button type="button" role="switch" aria-checked={p.on} aria-label={p.label} disabled={p.disabled} className="switch" onClick={() => p.set(!p.on)}>
      <i />
    </button>
  );
}

export function Select<V extends string | number>(p: { value: V; set: (v: V) => void; options: [V, string][]; label: string }) {
  return (
    <select aria-label={p.label} value={String(p.value)} onChange={(e) => {
      const hit = p.options.find((o) => String(o[0]) === e.target.value);
      if (hit) p.set(hit[0]);
    }}>
      {p.options.map(([v, text]) => <option key={String(v)} value={String(v)}>{text}</option>)}
    </select>
  );
}

export function Choices<V extends string>(p: { value: V; set: (v: V) => void; options: { v: V; label: string; note: string }[]; label: string }) {
  const name = useId();
  return (
    <div className="choices" role="radiogroup" aria-label={p.label}>
      {p.options.map((o) => (
        <label key={o.v} className={o.v === p.value ? "choice on" : "choice"}>
          <input type="radio" name={name} checked={o.v === p.value} onChange={() => p.set(o.v)} />
          <span><b>{o.label}</b><span className="note">{o.note}</span></span>
        </label>
      ))}
    </div>
  );
}

/** A destructive action that has to be pressed twice. */
export function Sure(p: { label: string; sure: string; act: () => void }) {
  const [armed, arm] = useState(false);
  useEffect(() => {
    if (!armed) return;
    const t = setTimeout(() => arm(false), 3000);
    return () => clearTimeout(t);
  }, [armed]);
  return (
    <button type="button" className={armed ? "quiet bad" : "quiet"} onClick={() => { if (armed) p.act(); arm(!armed); }}>
      {armed ? p.sure : p.label}
    </button>
  );
}

export function Keys({ combo }: { combo: string }) {
  return <span className="keys" dir="ltr">{combo.split("+").map((k) => <kbd key={k}>{k}</kbd>)}</span>;
}

const CODES: Record<string, string> = {
  Space: "Space", Enter: "Enter", Tab: "Tab", Insert: "Insert", Home: "Home", End: "End", PageUp: "PageUp", PageDown: "PageDown",
  Pause: "Pause", ScrollLock: "ScrollLock", Backquote: "`", Minus: "-", Equal: "=", BracketLeft: "[", BracketRight: "]",
  NumpadEnter: "Enter", Backspace: "Backspace", Delete: "Delete", ArrowLeft: "Left", ArrowRight: "Right", ArrowUp: "Up", ArrowDown: "Down", Escape: "Esc",
  Backslash: "\\", Semicolon: ";", Quote: "'", Comma: ",", Period: ".", Slash: "/",
};

/** Reads physical keys, so shortcuts work the same on an Arabic and an English keyboard layout. */
function comboOf(e: KeyboardEvent): { combo: string; valid: boolean } | null {
  const key = CODES[e.code] ?? /^Key([A-Z])$/.exec(e.code)?.[1] ?? /^Digit(\d)$/.exec(e.code)?.[1] ?? /^(F\d{1,2})$/.exec(e.code)?.[1] ?? e.code.replace(/^Numpad(\d)$/, "Num$1").match(/^Num\d$/)?.[0];
  if (!key) return null;
  const mods = [e.ctrlKey && "Ctrl", e.altKey && "Alt", e.shiftKey && "Shift", e.metaKey && "Win"].filter(Boolean);
  const alone = /^F\d+$/.test(key) || ["Pause", "ScrollLock", "Insert"].includes(key);
  return { combo: [...mods, key].join("+"), valid: alone || e.ctrlKey || e.altKey || e.metaKey };
}

export function Shortcut(p: { value: string; set: (v: string) => void; conflict: boolean; required?: boolean; /** Any key will do, even a bare one: it only acts while recording. */ free?: boolean; label: string }) {
  const t = useT();
  const [listening, listen] = useState(false);
  const [wrong, setWrong] = useState(false);
  const set = useRef(p.set);
  set.current = p.set;
  const { free } = p;
  useEffect(() => {
    if (!listening) return;
    void api.captureShortcut(true);
    const down = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (e.code === "Escape" && !free) return listen(false);
      const c = comboOf(e);
      if (!c) return;
      if (!c.valid && !free) return setWrong(true);
      set.current(c.combo);
      listen(false);
    };
    window.addEventListener("keydown", down, true);
    return () => {
      window.removeEventListener("keydown", down, true);
      void api.captureShortcut(false);
    };
  }, [listening, free]);
  return (
    <div className="shortcut">
      {(listening && wrong) && <span className="note bad">{t("badKeys")}</span>}
      {!listening && p.conflict && p.value && <span className="note bad">{t(free ? "sameKey" : "taken")}</span>}
      {!p.required && p.value && !listening && <button type="button" className="quiet" onClick={() => p.set("")}>{t("clear")}</button>}
      <button type="button" aria-label={p.label} className={listening ? "key-field on" : "key-field"} onClick={() => { setWrong(false); listen(!listening); }} onBlur={() => listen(false)}>
        {listening ? t("pressKeys") : p.value ? <Keys combo={p.value} /> : t("none")}
      </button>
    </div>
  );
}

const MIC_ERRORS: Record<string, [string, string]> = {
  notFound: ["ما لقيت ميكروفون موصول.", "No microphone is connected."],
  denied: ["ويندوز مانع البرامج من الميكروفون.", "Windows is blocking apps from the microphone."],
  busy: ["برنامج تاني مستعمل الميكروفون لحاله.", "Another program has exclusive use of the microphone."],
  failed: ["ما قدرت افتح الميكروفون.", "The microphone could not be opened."],
};

export function MicPicker(p: { name: string; gain: number; wave: Style; set: (v: string) => void; ar: boolean }) {
  const t = useT();
  const [mics, setMics] = useState<Mic[]>([]);
  const [level, setLevel] = useState(0);
  const [on, setOn] = useState(false);
  const [error, setError] = useState<string>();
  useEffect(() => void api.microphones().then(setMics), []);
  useEvent<number>("mic-level", setLevel);
  const test = async () => {
    setError(undefined);
    setOn(true);
    try { await api.micTest(p.name, p.gain); } catch (e) { setError(String(e)); }
    setOn(false);
  };
  return (
    <div className="mic">
      <div className="mic-line">
        <Select label={t("mic")} value={p.name} set={p.set} options={[["", t("defaultMic")], ...mics.map((m): [string, string] => [m.name, m.name])]} />
        <button type="button" className="button" disabled={on} onClick={() => void test()}>{on ? t("testing") : t("testMic")}</button>
      </div>
      <Wave className="mic-wave" style={p.wave} level={on ? level : 0} />
      {error && (
        <p className="note bad">
          {MIC_ERRORS[error]?.[p.ar ? 0 : 1] ?? error}{" "}
          {error === "denied" && <button type="button" className="link" onClick={() => void api.openPath("mic-privacy")}>{t("micPrivacy")}</button>}
        </p>
      )}
    </div>
  );
}

export function bytes(n: number) {
  return n >= 1e9 ? `${(n / 1e9).toFixed(2)} GB` : n >= 1e6 ? `${Math.round(n / 1e6)} MB` : `${Math.max(0, Math.round(n / 1e3))} kB`;
}

export function duration(s: number) {
  if (!Number.isFinite(s)) return "…";
  const h = Math.floor(s / 3600), m = Math.floor((s % 3600) / 60), sec = Math.floor(s % 60);
  return h ? `${h}:${String(m).padStart(2, "0")}:${String(sec).padStart(2, "0")}` : `${m}:${String(sec).padStart(2, "0")}`;
}

export type Page = Extract<Key, "home" | "history" | "models" | "dictionary" | "settings">;
