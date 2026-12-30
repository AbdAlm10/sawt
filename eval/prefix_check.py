"""Does finishing from an agreed prefix change accuracy? Replays every clip the way the app hears it:
passes over growing audio, then a final pass with and without the words two passes in a row agreed on.
usage: uv run --no-project eval/prefix_check.py model.gguf mmproj.gguf [step seconds]"""
import base64, io, json, re, socket, struct, subprocess, sys, time, unicodedata, urllib.request
from pathlib import Path
H = Path(__file__).parent; STEP = float(sys.argv[3]) if len(sys.argv) > 3 else 1.0
s = socket.socket(); s.bind(("127.0.0.1", 0)); port = s.getsockname()[1]; s.close()
srv = subprocess.Popen([str(H / "../src-tauri/engine/llama-server.exe"), "-m", sys.argv[1], "--mmproj", sys.argv[2], "--port", str(port), "-c", "2048", "-np", "1", "--cache-ram", "0", "--no-ui", "-t", "8", "--device", "Vulkan1", "-ngl", "99"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
B = f"http://127.0.0.1:{port}"
def norm(x):
    x = re.sub(r"[ؐ-ًؚ-ٰٟـ]", "", unicodedata.normalize("NFKC", x).lower())
    x = re.sub("[إأآٱ]", "ا", x).replace("ى", "ي").replace("ة", "ه").replace("ؤ", "و").replace("ئ", "ي")
    return re.sub(r"[^\w\s]|_", " ", x).split()
def dist(r, h):
    p = list(range(len(h) + 1))
    for i, x in enumerate(r, 1):
        c = [i]
        for j, y in enumerate(h, 1): c.append(min(p[j] + 1, c[-1] + 1, p[j - 1] + (x != y)))
        p = c
    return p[-1]
def load(f):
    d = f.read_bytes(); at = 12
    while True:
        k, n = d[at:at + 4], struct.unpack_from("<I", d, at + 4)[0]
        if k == b"fmt ": fmt = d[at + 8:at + 8 + n]
        if k == b"data": return fmt, d[at + 8:at + 8 + n]
        at += 8 + n + (n & 1)
def wav(fmt, pcm): return b"RIFF" + struct.pack("<I", 20 + len(fmt) + len(pcm)) + b"WAVEfmt " + struct.pack("<I", len(fmt)) + fmt + b"data" + struct.pack("<I", len(pcm)) + pcm
def ask(audio, pre=None):
    m = [{"role": "user", "content": [{"type": "input_audio", "input_audio": {"data": base64.b64encode(audio).decode(), "format": "wav"}}]}]
    if pre: m.append({"role": "assistant", "content": pre})
    t = time.perf_counter()
    r = json.loads(urllib.request.urlopen(urllib.request.Request(B + "/v1/chat/completions", json.dumps({"messages": m, "temperature": 0, "max_tokens": 400}).encode(), {"Content-Type": "application/json"})).read())
    x = r["choices"][0]["message"]["content"]
    return x if not pre or x.startswith("language") else pre + x, time.perf_counter() - t
def agreed(a, b, back):
    x, y = a.split(" "), b.split(" "); k = 0
    while k < min(len(x), len(y)) and x[k] == y[k]: k += 1
    keep = " ".join(y[:max(0, k - back)])
    return keep if "<asr_text>" in keep else None
def body(x): return x.split("<asr_text>")[-1]
try:
    while True:
        try: urllib.request.urlopen(B + "/health", timeout=1); break
        except Exception: time.sleep(.1)
    tot = {}
    for it in json.loads((H / "clips/manifest.json").read_text("utf-8")):
        fmt, pcm = load(H / "clips" / it["file"]); rate = struct.unpack_from("<I", fmt, 8)[0]; al = struct.unpack_from("<H", fmt, 12)[0]
        cut = lambda sec: wav(fmt, pcm[:int(sec * rate) // al * al]); dur = len(pcm) / rate
        a = b = ""; t = STEP
        while t < dur - .3: a, (b, _) = b, ask(cut(t)); t += STEP
        full, ft = ask(cut(dur)); ref = norm(it["ref"])
        T = tot.setdefault(it["set"], dict(n=0, w=0, full=0, ft=[], same=0, **{f"p{k}": 0 for k in (1, 2, 3)}, **{f"t{k}": [] for k in (1, 2, 3)}))
        T["n"] += 1; T["w"] += len(ref); T["full"] += dist(ref, norm(body(full))); T["ft"].append(ft)
        for back in (1, 2, 3):
            pre = agreed(a, b, back)
            z, zt = ask(cut(dur), pre); T[f"p{back}"] += dist(ref, norm(body(z))); T[f"t{back}"].append(zt)
            if back == 2: T["same"] += norm(body(z)) == norm(body(full))
    # Second question: may the provisional passes themselves start from the agreed words?
    for back in (2, 3, 4):
        C = {}
        for it in json.loads((H / "clips/manifest.json").read_text("utf-8")):
            fmt, pcm = load(H / "clips" / it["file"]); rate = struct.unpack_from("<I", fmt, 8)[0]; al = struct.unpack_from("<H", fmt, 12)[0]
            cut = lambda sec: wav(fmt, pcm[:int(sec * rate) // al * al]); dur = len(pcm) / rate; ref = norm(it["ref"])
            a = b = ""; t = STEP; c = C.setdefault(it["set"], [0, 0, []])
            while t < dur - .3:
                z, zt = ask(cut(t), agreed(a, b, back)); a, b = b, z; c[2].append(zt); t += STEP
            z, _ = ask(cut(dur), agreed(a, b, back)); c[0] += dist(ref, norm(body(z))); c[1] += len(ref)
        print(f"chained, hold back {back}: " + "  ".join(f"{k} {100*c[0]/c[1]:.1f}% (pass {1000*sorted(c[2])[len(c[2])//2]:.0f} ms, slowest 10% {1000*sorted(c[2])[len(c[2])*9//10]:.0f})" for k, c in C.items()))
    med = lambda v: 1000 * sorted(v)[len(v) // 2]
    for k, T in tot.items():
        print(f"{k:4} n={T['n']:2} | full {100*T['full']/T['w']:5.1f}% {med(T['ft']):4.0f} ms |" + "".join(f" hold back {b}: {100*T[f'p{b}']/T['w']:5.1f}% {med(T[f't{b}']):4.0f} ms |" for b in (1, 2, 3)) + f" identical (2): {T['same']}/{T['n']}")
finally: srv.kill()
