import { useEffect, useState } from "react";
import { api, useEvent, type Entry } from "./api";
import { useT } from "./i18n";
import type { Shell } from "./main";
import { Sure } from "./ui";

const STEP = 60;

export function EntryRow({ entry, onDelete }: { entry: Entry; onDelete?: () => void }) {
  const t = useT();
  const [copied, setCopied] = useState(false);
  const copy = async () => {
    if (!(await api.copyText(entry.text))) return;
    setCopied(true);
    setTimeout(() => setCopied(false), 1400);
  };
  const when = new Date(entry.id).toLocaleString(document.documentElement.lang === "ar" ? "ar-SY-u-nu-latn" : "en-GB", { day: "numeric", month: "short", hour: "numeric", minute: "2-digit" });
  return (
    <article className="entry">
      <p dir="auto">{entry.text}</p>
      <footer>
        <span className="note">{when}{entry.app && <>، <bdi>{entry.app}</bdi></>}</span>
        <button type="button" className="quiet" onClick={() => void copy()}>{t(copied ? "copied" : "copy")}</button>
        {onDelete && <button type="button" className="quiet" onClick={onDelete}>{t("delete")}</button>}
      </footer>
    </article>
  );
}

export function History(s: Shell) {
  const t = useT();
  const [query, setQuery] = useState("");
  const [limit, setLimit] = useState(STEP);
  const [rows, setRows] = useState<Entry[]>();
  useEffect(() => {
    const id = setTimeout(() => void api.history(query, limit).then(setRows), query ? 120 : 0);
    return () => clearTimeout(id);
  }, [query, limit]);
  useEvent<Entry>("history", (e) => { if (!query) setRows((r) => [e, ...(r ?? [])]); });
  const remove = async (id: number | null) => {
    await api.deleteHistory(id);
    setRows((r) => (id === null ? [] : r?.filter((e) => e.id !== id)));
  };
  return (
    <>
      <div className="heading">
        <h1>{t("history")}</h1>
        {!!rows?.length && <Sure label={t("deleteAll")} sure={t("sureDeleteAll")} act={() => void remove(null)} />}
      </div>
      {(s.settings.history || !!rows?.length || query) && <input type="search" className="search" dir="auto" placeholder={t("searchHistory")} aria-label={t("searchHistory")} value={query} onChange={(e) => { setQuery(e.target.value); setLimit(STEP); }} />}
      {rows?.map((e) => <EntryRow key={e.id} entry={e} onDelete={() => void remove(e.id)} />)}
      {rows && rows.length >= limit && <button type="button" className="button" onClick={() => setLimit(limit + STEP)}>{t("seeAll")}</button>}
      {rows?.length === 0 && <p className="note">{t(query ? "noResults" : s.settings.history ? "noRecent" : "historyOff")}</p>}
    </>
  );
}

export function Dictionary(s: Shell) {
  const t = useT();
  const [term, setTerm] = useState("");
  const [heard, setHeard] = useState("");
  const list = s.settings.dictionary;
  return (
    <>
      <h1>{t("dictionary")}</h1>
      <p className="note lead">{t("dictIntro")}</p>
      <form className="dict-form" onSubmit={(e) => {
        e.preventDefault();
        const w = term.trim();
        if (!w) return;
        s.change({ dictionary: [{ term: w, heard: heard.trim() }, ...list.filter((d) => d.term !== w)] });
        setTerm("");
        setHeard("");
      }}>
        <label><span>{t("term")}</span><input dir="auto" value={term} placeholder={t("termPh")} onChange={(e) => setTerm(e.target.value)} /></label>
        <label className="wide"><span>{t("heard")}</span><input dir="auto" value={heard} placeholder={t("heardPh")} onChange={(e) => setHeard(e.target.value)} /></label>
        <button type="submit" className="button primary" disabled={!term.trim()}>{t("add")}</button>
      </form>
      {list.length === 0 && <p className="note">{t("noTerms")}</p>}
      <ul className="terms">
        {list.map((d) => (
          <li key={d.term}>
            <bdi>{d.term}</bdi>
            <span className="note" dir="auto">{d.heard}</span>
            <button type="button" className="quiet" onClick={() => s.change({ dictionary: list.filter((x) => x !== d) })}>{t("delete")}</button>
          </li>
        ))}
      </ul>
    </>
  );
}
