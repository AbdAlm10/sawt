"""Can the model's own confidence tell Arabic from English speech, from the first seconds alone?
usage: uv run --no-project eval/language_probe.py model.gguf mmproj.gguf"""
import base64, json, re, socket, struct, subprocess, sys, time, unicodedata, urllib.request
from pathlib import Path
H = Path(__file__).parent
s = socket.socket(); s.bind(("127.0.0.1", 0)); port = s.getsockname()[1]; s.close()
srv = subprocess.Popen([str(H / "../src-tauri/engine/llama-server.exe"), "-m", sys.argv[1], "--mmproj", sys.argv[2], "--port", str(port), "-c", "2048", "-np", "1", "--cache-ram", "0", "--no-ui", "-t", "8", "--device", "Vulkan1", "-ngl", "99"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
B = f"http://127.0.0.1:{port}"
def norm(x):
    x = re.sub(r"[\u064b-\u065f\u0670\u0640]", "", unicodedata.normalize("NFKC", x).lower())
    x = re.sub("[إأآٱ]", "ا", x).replace("ى", "ي").replace("ة", "ه").replace("ؤ", "و").replace("ئ", "ي")
    return re.sub(r"[^\w\s]|_", " ", x).split()
def dist(r, h):
    p = list(range(len(h) + 1))
    for i, x in enumerate(r, 1):
        c = [i]
        for j, y in enumerate(h, 1): c.append(min(p[j] + 1, c[-1] + 1, p[j - 1] + (x != y)))
        p = c
    return p[-1]
def load(f, sec=None):
    d = f.read_bytes(); at = 12
    while True:
        k, n = d[at:at + 4], struct.unpack_from("<I", d, at + 4)[0]
        if k == b"fmt ": fmt = d[at + 8:at + 8 + n]
        if k == b"data": pcm = d[at + 8:at + 8 + n]; break
        at += 8 + n + (n & 1)
    if sec: pcm = pcm[:int(sec * struct.unpack_from("<I", fmt, 4)[0] * struct.unpack_from("<H", fmt, 12)[0])]
    return b"RIFF" + struct.pack("<I", 20 + len(fmt) + len(pcm)) + b"WAVEfmt " + struct.pack("<I", len(fmt)) + fmt + b"data" + struct.pack("<I", len(pcm)) + pcm
def ask(wav, tag):
    m = [{"role": "user", "content": [{"type": "input_audio", "input_audio": {"data": base64.b64encode(wav).decode(), "format": "wav"}}]}]
    if tag: m.append({"role": "assistant", "content": f"language {tag}<asr_text>"})
    r = json.loads(urllib.request.urlopen(urllib.request.Request(B + "/v1/chat/completions", json.dumps({"messages": m, "temperature": 0, "max_tokens": 400}).encode(), {"Content-Type": "application/json"}), timeout=120).read())
    return r["choices"][0]["message"]["content"].split("<asr_text>")[-1]
try:
    t0 = time.time()
    while True:
        if srv.poll() is not None or time.time() - t0 > 120: raise SystemExit("engine did not start")
        try: urllib.request.urlopen(B + "/health", timeout=1); break
        except Exception: time.sleep(.1)
    items = json.loads((H / "clips/manifest.json").read_text("utf-8"))
    def probe(wav, tag):
        m = [{"role": "user", "content": [{"type": "input_audio", "input_audio": {"data": base64.b64encode(wav).decode(), "format": "wav"}}]}, {"role": "assistant", "content": f"language {tag}<asr_text>"}]
        t = time.perf_counter()
        r = json.loads(urllib.request.urlopen(urllib.request.Request(B + "/v1/chat/completions", json.dumps({"messages": m, "temperature": 0, "max_tokens": 24, "logprobs": True, "top_logprobs": 1}).encode(), {"Content-Type": "application/json"}), timeout=120).read())["choices"][0]
        l = [q["logprob"] for q in (r.get("logprobs") or {}).get("content") or []]
        return r["message"]["content"].split("<asr_text>")[-1], sum(l) / max(len(l), 1), time.perf_counter() - t
    latin = lambda t: len(re.findall("[A-Za-z]", t)) > len(re.findall("[ء-ي]", t))
    for sec in (1.2, 1.8, 2.5, 4.0):
        rows = []
        for x in items:
            w = load(H / "clips" / x["file"], sec); a, la, ta = probe(w, "Arabic,English"); e, le, te = probe(w, "English")
            rows.append((x["set"] == "en", latin(e), latin(a), le - la, ta + te, x["file"], a[:40], e[:40]))
        for margin in (-0.1, 0.0, 0.1, 0.2, 0.35):
            pick = lambda r: r[2] or (r[1] and r[3] > margin)
            print(f"{sec} s, margin {margin:+.2f}: Arabic taken for English {sum(pick(r) for r in rows if not r[0])}/{sum(not r[0] for r in rows)}, English missed {sum(not pick(r) for r in rows if r[0])}/{sum(r[0] for r in rows)}", flush=True)
        print("   median cost", round(1000 * sorted(r[4] for r in rows)[len(rows) // 2]), "ms; closest calls:", [(r[5], round(r[3], 2), r[6], r[7]) for r in sorted((r for r in rows if r[1] and not r[2] and abs(r[3]) < .35), key=lambda r: abs(r[3]))][:4], flush=True)
finally: srv.kill()
