"""Measure real accuracy and latency of an ASR GGUF through llama-server.

usage: uv run --no-project eval/bench.py --model M.gguf --mmproj P.gguf --device Vulkan1 [--lang Arabic|auto]
                                         [--context "VS Code, React"] [--sets syr,cs] [--out name]
WER/CER use the usual Arabic normalisation (alef/ya/ta-marbuta folded, diacritics and punctuation dropped).
"""
import argparse, base64, json, re, socket, statistics, subprocess, time, unicodedata, urllib.request, wave
from pathlib import Path

HERE = Path(__file__).parent
SERVER = Path.home() / "AppData/Local/Microsoft/WinGet/Packages/ggml.llamacpp_Microsoft.Winget.Source_8wekyb3d8bbwe/llama-server.exe"
ap = argparse.ArgumentParser()
ap.add_argument("--server", default=str(SERVER))
ap.add_argument("--model", required=True); ap.add_argument("--mmproj", required=True)
ap.add_argument("--device", default="Vulkan1"); ap.add_argument("--threads", default="8")
ap.add_argument("--lang", default="Arabic"); ap.add_argument("--context", default="")
ap.add_argument("--sets", default="syr,cs,msa,en"); ap.add_argument("--out", default="run")
ap.add_argument("--show", type=int, default=2)
a = ap.parse_args()


def norm(s):
    s = unicodedata.normalize("NFKC", s).lower()
    s = re.sub(r"[ؐ-ًؚ-ٰٟۖ-ۭـ]", "", s)
    s = re.sub("[إأآٱ]", "ا", s).replace("ى", "ي").replace("ة", "ه").replace("ؤ", "و").replace("ئ", "ي")
    s = re.sub(r"[^\w\s]|_", " ", s)
    return " ".join(s.split())


def dist(r, h):
    prev = list(range(len(h) + 1))
    for i, x in enumerate(r, 1):
        cur = [i]
        for j, y in enumerate(h, 1):
            cur.append(min(prev[j] + 1, cur[-1] + 1, prev[j - 1] + (x != y)))
        prev = cur
    return prev[-1]


with socket.socket() as s:
    s.bind(("127.0.0.1", 0)); port = s.getsockname()[1]
cmd = [a.server, "-m", a.model, "--mmproj", a.mmproj, "--host", "127.0.0.1", "--port", str(port), "-c", "4096",
       "-np", "1", "-t", a.threads, "--no-ui", "--cache-ram", "0", "--device", a.device]
cmd += ["-ngl", "0", "--no-mmproj-offload"] if a.device == "none" else ["-ngl", "99"]
log = open(HERE / "server.log", "w")
t0 = time.perf_counter()
srv = subprocess.Popen(cmd, stdout=log, stderr=log)
base = f"http://127.0.0.1:{port}"
try:
    while True:
        try:
            if urllib.request.urlopen(base + "/health", timeout=1).status == 200:
                break
        except Exception:
            if srv.poll() is not None:
                raise SystemExit("server died, see eval/server.log")
            time.sleep(0.05)
    load = time.perf_counter() - t0

    def ask(wav):
        msgs = [{"role": "system", "content": a.context}] if a.context else []
        msgs.append({"role": "user", "content": [{"type": "input_audio", "input_audio": {
            "data": base64.b64encode(wav).decode(), "format": "wav"}}]})
        if a.lang != "auto":
            msgs.append({"role": "assistant", "content": f"language {a.lang}<asr_text>"})
        body = json.dumps({"messages": msgs, "temperature": 0, "max_tokens": 400}).encode()
        t = time.perf_counter()
        r = json.loads(urllib.request.urlopen(urllib.request.Request(
            base + "/v1/chat/completions", body, {"Content-Type": "application/json"}), timeout=300).read())
        return r["choices"][0]["message"]["content"], time.perf_counter() - t

    items = [i for i in json.loads((HERE / "clips/manifest.json").read_text("utf-8")) if i["set"] in a.sets.split(",")]
    first = None
    res = []
    for it in items:
        p = HERE / "clips" / it["file"]
        raw = p.read_bytes()
        try:
            with wave.open(str(p)) as w:
                dur = w.getnframes() / w.getframerate()
        except Exception:
            dur = 0
        txt, dt = ask(raw)
        first = first or dt
        txt = re.sub(r"^.*?<asr_text>", "", txt, flags=re.S).strip()
        r, h = norm(it["ref"]), norm(txt)
        res.append(dict(it, hyp=txt, dur=dur, dt=dt, we=dist(r.split(), h.split()), wn=len(r.split()), ce=dist(r, h), cn=len(r)))
finally:
    srv.terminate(); srv.wait()

print(f"== {a.out}: {Path(a.model).name} on {a.device}, lang={a.lang}, load {load:.2f}s, first request {first*1000:.0f} ms")
for s in a.sets.split(","):
    g = [r for r in res if r["set"] == s]
    if not g: continue
    d = sum(r["dur"] for r in g)
    print(f"  {s:4} n={len(g):2} WER {100*sum(r['we'] for r in g)/max(1,sum(r['wn'] for r in g)):5.1f}  CER {100*sum(r['ce'] for r in g)/max(1,sum(r['cn'] for r in g)):5.1f}"
          f"  median {1000*statistics.median(r['dt'] for r in g):5.0f} ms for {statistics.median(r['dur'] for r in g):4.1f}s audio  RTF {sum(r['dt'] for r in g)/max(d,.1):.3f}")
    for r in g[:a.show]:
        print("     REF", r["ref"][:230]); print("     HYP", r["hyp"][:230])
(HERE / f"result_{a.out}.json").write_text(json.dumps(dict(load=load, first=first, rows=res), ensure_ascii=False, indent=1), "utf-8")
