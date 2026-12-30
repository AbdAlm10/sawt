"""Accuracy of the complete application pipeline, not just of the model.
usage: uv run --no-project eval/pipeline_check.py model.gguf mmproj.gguf [device|cpu] [speed]"""
import json, math, random, re, struct, subprocess, sys, unicodedata, wave
from pathlib import Path
H = Path(__file__).parent; C = H / "clips"; exe = H / "../target/release/examples/transcribe.exe"
dev = sys.argv[3] if len(sys.argv) > 3 else "Vulkan1"; speed = sys.argv[4] if len(sys.argv) > 4 else "2"
def norm(x):
    x = re.sub(r"[\u0610-\u061a\u064b-\u065f\u0670\u0640]", "", unicodedata.normalize("NFKC", x).lower())
    x = re.sub("[إأآٱ]", "ا", x).replace("ى", "ي").replace("ة", "ه").replace("ؤ", "و").replace("ئ", "ي")
    return re.sub(r"[^\w\s]|_", " ", x).split()
def dist(r, h):
    p = list(range(len(h) + 1))
    for i, x in enumerate(r, 1):
        c = [i]
        for j, y in enumerate(h, 1): c.append(min(p[j] + 1, c[-1] + 1, p[j - 1] + (x != y)))
        p = c
    return p[-1]
def samples(f):
    d = f.read_bytes(); at = 12
    while True:
        k, n = d[at:at + 4], struct.unpack_from("<I", d, at + 4)[0]
        if k == b"fmt ": ch, rate, bits = struct.unpack_from("<H", d, at + 10)[0], struct.unpack_from("<I", d, at + 12)[0], struct.unpack_from("<H", d, at + 22)[0]
        if k == b"data":
            b = d[at + 8:at + 8 + n]; v = struct.unpack(f"<{len(b)//(bits//8)}{'h' if bits == 16 else 'f'}", b)
            v = [x / 32768 for x in v[::ch]] if bits == 16 else list(v[::ch])
            assert rate == 16000, rate
            return v
        at += 8 + n + (n & 1)
def write(name, v):
    with wave.open(str(C / name), "wb") as w:
        w.setnchannels(1); w.setsampwidth(2); w.setframerate(16000); w.writeframes(struct.pack(f"<{len(v)}h", *(int(max(-1, min(1, x)) * 32000) for x in v)))
    return C / name
items = json.loads((C / "manifest.json").read_text("utf-8")); by = {i["file"]: i for i in items}
random.seed(1); quiet = [random.gauss(0, .0008) for _ in range(16000)]
both = samples(C / "msa_002.wav") + quiet + samples(C / "en_001.wav") + quiet + samples(C / "syr_008.wav")
extra = {"both": write("x_both.wav", both), "noise": write("x_noise.wav", [random.gauss(0, .03) for _ in range(16000 * 6)]),
         "hum": write("x_hum.wav", [.05 * math.sin(i / 16000 * 2 * math.pi * 120) + random.gauss(0, .01) for i in range(16000 * 6)])}
out = subprocess.run([str(exe), str(H / "../src-tauri/engine/llama-server.exe"), sys.argv[1], sys.argv[2], dev, speed] + [str(C / i["file"]) for i in items] + [str(p) for p in extra.values()], capture_output=True, text=True, encoding="utf-8")
if out.returncode: print(out.stderr[-1500:]); raise SystemExit(1)
got = {Path(r["file"]).name: r for r in map(json.loads, out.stdout.splitlines())}
for s in ("syr", "cs", "msa", "en"):
    g = [(by[f], r) for f, r in got.items() if f in by and by[f]["set"] == s]
    e = sum(dist(norm(i["ref"]), norm(r["text"])) for i, r in g); n = sum(len(norm(i["ref"])) for i, _ in g); l = sorted(r["latency"] for _, r in g)
    print(f"{s:4} n={len(g):2} errors {100*e/n:5.1f}%  time to text after stopping: median {l[len(l)//2]} ms, worst {l[-1]} ms")
    if s == "en": print("     ", [r["text"][:38] for _, r in g if len(re.findall("[A-Za-z]", r["text"])) < len(r["text"]) / 2] or "all in English")
    else: print("     ", [(i["file"], r["text"][:45]) for i, r in g if len(re.findall("[A-Za-z]", r["text"])) > len(r["text"]) / 2] or "all in Arabic")
for k, p in extra.items(): print(f"{k}: {got[p.name]['text'][:420]!r}")
print("failures:", [r for r in got.values() if r["error"]])
