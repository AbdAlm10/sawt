"""Fetch a small, fixed evaluation set (kept out of git; audio belongs to its owners).

  syr   Syrian speech (SYRA)            - podcasts / broadcast, short clips
  cs    Syrian tech talk, Arabic+English - ~30 s chunks, only rows with Latin words
  msa   FLEURS ar_eg                     - read Modern Standard Arabic
  en    FLEURS en_us                     - read English

usage: uv run --no-project eval/fetch_clips.py [per-set count]
"""
import json, re, sys, time, urllib.parse, urllib.request
from pathlib import Path

ROOT = Path(__file__).parent / "clips"
API = "https://datasets-server.huggingface.co"
N = int(sys.argv[1]) if len(sys.argv) > 1 else 24


def get(url, binary=False, tries=6):
    for i in range(tries):
        try:
            with urllib.request.urlopen(url, timeout=90) as r:
                data = r.read()
            return data if binary else json.loads(data)
        except Exception as e:
            err = e
            time.sleep(2 + 3 * i)
    raise err


def rows(ds, cfg, split, offset, length):
    q = urllib.parse.urlencode(dict(dataset=ds, config=cfg, split=split, offset=offset, length=length))
    return get(f"{API}/rows?{q}")["rows"]


def save(tag, i, row, text_key):
    r = row["row"]
    dst = ROOT / f"{tag}_{i:03d}.wav"
    if not dst.exists():
        dst.write_bytes(get(r["audio"][0]["src"], binary=True))
    return {"file": dst.name, "set": tag, "ref": r[text_key].strip()}


ROOT.mkdir(parents=True, exist_ok=True)
out = []

# Spread over the whole corpus so one podcast host does not dominate.
picked = 0
for k in range(N * 2):
    if picked == N:
        break
    for row in rows("Overtech/syrian-arabic-speech-dataset", "default", "train", 300 + k * 490, 3):
        if 3 <= row["row"]["duration"] <= 14:
            out.append(save("syr", picked, row, "transcript_text"))
            picked += 1
            break

picked = 0
for off in range(0, 400, 20):
    if picked >= N // 3:
        break
    for row in rows("GraduationTeam/syrian-arabic-tech-speech-with-code-switching", "default", "train", off, 20):
        r = row["row"]
        if len(re.findall(r"[A-Za-z]{2,}", r["sentence"])) >= 3 and r["end_time"] - r["start_time"] <= 30:
            out.append(save("cs", picked, row, "sentence"))
            picked += 1
            break

for tag, cfg in (("msa", "ar_eg"), ("en", "en_us")):
    for i, row in enumerate(rows("google/fleurs", cfg, "validation", 0, N // 3)):
        out.append(save(tag, i, row, "transcription"))

(ROOT / "manifest.json").write_text(json.dumps(out, ensure_ascii=False, indent=1), encoding="utf-8")
print({t: sum(o["set"] == t for o in out) for t in ("syr", "cs", "msa", "en")})
