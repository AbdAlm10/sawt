# Third-party components

| Component | Use | Licence |
|---|---|---|
| [llama.cpp / ggml](https://github.com/ggml-org/llama.cpp) | speech engine (separate process) | MIT, Copyright (c) 2023-2026 The ggml authors |
| [LLVM OpenMP](https://openmp.llvm.org) | threading for the engine | Apache 2.0 with LLVM exceptions, see `engine/LICENSE-LLVM-OpenMP` |
| [Tauri](https://tauri.app), [cpal](https://github.com/RustAudio/cpal), [earshot](https://github.com/pykeio/earshot), [React](https://react.dev) | application, audio capture, voice detection, interface | MIT and/or Apache 2.0 |
| [Readex Pro](https://github.com/ThomasJockin/readexpro) | typeface | SIL Open Font License 1.1 |
| [FLEURS](https://huggingface.co/datasets/google/fleurs) | `sample.wav`, used by the speed test | CC BY 4.0, Google |

Models are not bundled. They are downloaded by the user, each under its own licence:

* **Audar-ASR-V1-Flash**: AudarAI Open License v1.0
* **Audar-ASR-V1-Turbo**: AudarAI Community License v1.0. Personal and limited commercial use; larger companies need a licence from AudarAI.
* **Qwen3-ASR**: Apache 2.0

## MIT licence (llama.cpp / ggml)

Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files (the "Software"), to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
