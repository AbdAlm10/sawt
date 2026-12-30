# SAWT صوت

Local, Arabic-first voice typing for Windows. Press a shortcut in any application, talk, and the text appears at the cursor. Nothing leaves the machine.

## How it is put together

| Part | Where | Job |
|---|---|---|
| `crates/sawt-core` | portable Rust, no Windows code | resampling, voice detection, segmentation, streaming pipeline, text clean-up, model catalogue and downloads, engine client, history, settings |
| `src-tauri` | Windows app (Tauri 2) | shortcuts, microphone, text insertion, native widget, engine lifecycle, tray |
| `ui` | React + TypeScript | settings window; exists only while it is open |
| `src-tauri/engine` | llama.cpp (`llama-server`) | runs the model in its own process, on Vulkan or CPU |

Decisions worth knowing:

* **Speech is cut only at pauses** and every finished segment is transcribed while the user keeps talking. When speech stops, the open segment is decoded speculatively, so the text is usually ready before the key is released.
* **Language is detected, not forced.** Forcing Arabic makes this model family *translate* English sentences (79 % WER instead of 6 %) and gains nothing on Arabic.
* **The microphone is kept prepared but stopped.** Preparing takes 80-450 ms, starting a prepared one about 12 ms.
* **The widget is Direct2D, not a web view**, and shortcuts use `RegisterHotKey`. Idle cost is zero CPU.
* **While the widget is open the keyboard belongs to SAWT**, so Enter cannot press something in the page behind it. That takes a keyboard hook, which exists only from the start of a recording until its text is written; keys are compared with the cancel and submit keys and forgotten.
* **Settled words are reused.** Words two passes agreed on are given to the next one, which only writes the rest: three times faster at the same accuracy (`eval/prefix_check.py`).
* **Models are found, not duplicated.** The Hugging Face cache (Unsloth) and LM Studio's folder are searched before anything is downloaded.

## Build

Everything lives in the project folder: Rust and GCC in `.toolchain`, Bun for the UI.

```bash
. scripts/env.sh
powershell -File scripts/engine.ps1          # copies llama.cpp from the winget package ggml.llamacpp
(cd ui && bun install && bunx tsc --noEmit && bun build.ts)
./ui/node_modules/.bin/tauri.exe build       # target/release/bundle/nsis/SAWT_*_x64-setup.exe
```

A folder named `data` next to `sawt.exe` makes an installation portable.

## Test

```bash
cargo test                                   # core, shortcuts, downloads
cargo test -p sawt -- --ignored --nocapture  # opens the real microphone, discards the audio
uv run --no-project --python 3.13 eval/fetch_clips.py          # Syrian, mixed, MSA and English test speech
uv run --no-project --python 3.13 eval/bench.py --model M.gguf --mmproj P.gguf --device Vulkan1 --lang auto

cargo build --release -p sawt --features tauri/custom-protocol,test-hooks --target-dir target/e2e
powershell -File eval/e2e.ps1 -Clips syr_002.wav -Scenario toggle     # hold restart cancel switch crash click enter escape lock
powershell -File eval/browser.ps1             # keys and text in a real browser
bun eval/commands_test.ts                    # every settings command, in the real window
bun eval/ui_test.ts <folder>                 # clicks through settings, themes and download pause, with screenshots
powershell -File eval/install_test.ps1 -Setup <setup.exe> -Dir <empty folder>
powershell -File eval/energy.ps1 ...         # battery drain per device; must run unplugged
```

The test clips belong to their owners and are not redistributed; see `eval/fetch_clips.py` for sources.
