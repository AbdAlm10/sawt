"""Which language tag makes a model write what was said instead of translating it?
usage: uv run --no-project eval/language_check.py model.gguf mmproj.gguf"""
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
    items = json.loads((H / "clips/manifest.json").read_text("utf-8")); arabic = lambda t: len(re.findall("[\u0621-\u064a]", t)) > len(re.findall("[A-Za-z]", t))
    for tag in (None, "Arabic", "English", "Arabic,English"):
        row = []
        for st in ("syr", "cs", "msa", "en"):
            e = n = 0
            for x in (i for i in items if i["set"] == st):
                r = norm(x["ref"]); e += dist(r, norm(ask(load(H / "clips" / x["file"]), tag))); n += len(r)
            row.append(f"{st} {100*e/n:5.1f}%")
        wrong = [0, 0, 0, 0]
        for x in items:
            for sec in (1.2, 2.5):
                t = ask(load(H / "clips" / x["file"], sec), tag); en = x["set"] == "en"
                if norm(t): wrong[2 * en] += arabic(t) == en; wrong[2 * en + 1] += 1
        print(f"{tag or 'automatic':15}", "  ".join(row), f"| short snippets in the wrong script: Arabic {wrong[0]}/{wrong[1]}, English {wrong[2]}/{wrong[3]}", flush=True)
finally: srv.kill()
