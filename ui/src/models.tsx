import { useCallback, useEffect, useState } from "react";
import { api, useEvent, type Model, type ModelList, type Progress } from "./api";
import { useT, type Key } from "./i18n";
import type { Shell } from "./main";
import { Sure, bytes, duration } from "./ui";

const TIER: Record<Model["tier"], Key> = {
  performance: "tierPerformance", balanced: "tierBalanced", accuracy: "tierAccuracy", alternative: "tierAlternative", custom: "tierCustom",
};
const ERROR: Partial<Record<Progress["status"], Key>> = { network: "errNetwork", disk: "errDisk", corrupt: "errCorrupt" };

/** What we would recommend on this machine: judged by graphics memory, then by system memory. */
export function pick(list: ModelList): string {
  const vram = Math.max(0, ...list.devices.filter((d) => !d.integrated).map((d) => d.totalMb));
  return vram >= 3500 ? "audar-turbo-q4" : "audar-flash-q4";
}

export function useDownloads() {
  const [list, setList] = useState<ModelList>();
  const [progress, setProgress] = useState<Record<string, Progress>>({});
  const reload = useCallback(() => void api.models().then(setList), []);
  useEffect(reload, [reload]);
  useEvent<Progress>("download", (p) => {
    setProgress((all) => ({ ...all, [p.id]: p }));
    if (p.status !== "running") reload();
  });
  const start = (id: string) => {
    setProgress(({ [id]: _, ...rest }) => rest);
    void api.downloadModel(id).then(reload);
  };
  return { list, progress, reload, start };
}

type Downloads = ReturnType<typeof useDownloads>;

export function ModelRow({ m, list, dl, badge, settings, change }: { m: Model; list: ModelList; dl: Downloads; badge?: string } & Shell) {
  const t = useT();
  const p = dl.progress[m.id];
  const active = list.active === m.id;
  const vram = Math.max(0, ...list.devices.filter((d) => !d.integrated).map((d) => d.totalMb));
  const error = p && ERROR[p.status];
  const done = m.downloading && p?.status === "running" ? p.done : m.partial;
  return (
    <article className={active ? "model on" : "model"}>
      <div className="model-main">
        <h3><bdi>{m.name}</bdi> {m.quant && <span className="tag" dir="ltr">{m.quant}</span>}{badge && <span className="tag accent">{badge}</span>}</h3>
        <p className="note">{t(TIER[m.tier])}{m.source && m.source !== "sawt" && <> {t("from", { s: m.source })}.</>}</p>
        <p className="figures">
          <bdi>{bytes(m.bytes)}</bdi>
          <span>{t("memory")} <bdi>~{(m.memoryMb / 1024).toFixed(1)} GB</bdi></span>
          {m.licenseUrl && <button type="button" className="link" onClick={() => void api.openPath(m.id)}>{t("license")}: <bdi>{m.license}</bdi></button>}
        </p>
        {!m.source && m.memoryMb > Math.max(vram, 1300) && <p className="note bad">{t("heavy")}</p>}
        {!m.source && m.license.includes("Community") && <p className="note">{t("communityNote")}</p>}
        {(m.downloading || m.partial > 0) && (
          <div className={m.downloading ? "progress" : "progress paused"}>
            <progress max={m.bytes} value={done} aria-label={m.name} />
            <span className="note"><bdi>{bytes(done)} / {bytes(m.bytes)}</bdi>{!m.downloading && !error && <>، {t("paused")}</>}{m.downloading && p && p.speed > 0 && <>، <bdi>{bytes(p.speed)}/s</bdi>، {t("left", { t: duration((p.total - p.done) / p.speed) })}</>}</span>
          </div>
        )}
        {error && !m.downloading && <p className="note bad" role="alert">{t(error)}</p>}
      </div>
      {m.wer !== null && <div className="wer"><b>{Math.round(m.wer)}%</b><span>{t("wer")}</span></div>}
      <div className="model-act">
        {m.downloading ? (
          <button type="button" className="button" onClick={() => void api.pauseDownload(m.id)}>{t("pause")}</button>
        ) : m.partial > 0 ? (
          <button type="button" className="button primary" onClick={() => dl.start(m.id)}>{t("resume")}</button>
        ) : !m.source ? (
          <button type="button" className={badge ? "button primary" : "button"} onClick={() => dl.start(m.id)}>{t("download")}</button>
        ) : active ? (
          <span className="using">{t("inUse")}</span>
        ) : (
          <button type="button" className="button" onClick={() => { change({ model: m.id }); setTimeout(dl.reload, 250); }}>{t("use")}</button>
        )}
        {(m.downloading || m.partial > 0) && <Sure label={t("cancel")} sure={t("sureCancel")} act={() => void api.cancelDownload(m.id).then(dl.reload)} />}
        {m.source === "sawt" && settings.onboarded && <Sure label={t("delete")} sure={t("sureDelete")} act={() => void api.deleteModel(m.id).finally(dl.reload)} />}
      </div>
    </article>
  );
}

export function Models(s: Shell) {
  const t = useT();
  const dl = useDownloads();
  const { list } = dl;
  if (!list) return <h1>{t("models")}</h1>;
  const best = pick(list);
  // Installed first, then what suits this machine.
  const rows = [...list.rows].sort((a, b) => Number(!!b.source) - Number(!!a.source) || Number(b.id === best) - Number(a.id === best));
  return (
    <>
      <h1>{t("models")}</h1>
      <p className="note lead">{t("modelsIntro")}</p>
      <label className="row">
        <span className="row-text"><span className="row-label">{t("autoModel")}</span><span className="note">{t("autoModelNote")}</span></span>
        <button type="button" role="switch" aria-checked={s.settings.model === "auto"} aria-label={t("autoModel")} className="switch" onClick={() => { s.change({ model: s.settings.model === "auto" ? list.active ?? "auto" : "auto" }); setTimeout(dl.reload, 250); }}><i /></button>
      </label>
      <div className="models">
        {rows.map((m) => <ModelRow key={m.id} m={m} list={list} dl={dl} badge={m.id === best && !m.source ? t("recommended") : undefined} {...s} />)}
      </div>
    </>
  );
}
