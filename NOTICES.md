# Parts made by others

These are not in this repo. `app/get-parts.sh` fetches them, and `app/build.sh` puts them into the app. Whoever passes a built Ronin on has to pass these notices on too.

| Part | Made by | Licence |
| --- | --- | --- |
| [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) 2.0.4, runs the built-in voice | The k2-fsa team | Apache-2.0 |
| [ONNX Runtime](https://github.com/microsoft/onnxruntime) 1.28.0 | Microsoft | MIT |
| [llama.cpp](https://github.com/ggml-org/llama.cpp) b13710, runs the small model | The ggml authors | MIT |
| [Supertonic 3](https://huggingface.co/Supertone/supertonic-3), the built-in voice: its code | Supertone Inc. | MIT |
| [CAM++ zh-en](https://www.modelscope.cn/models/iic/speech_campplus_sv_zh_en_16k-common_advanced) from [3D-Speaker](https://github.com/modelscope/3D-Speaker), tells whose voice it is | Alibaba Group, 3D-Speaker team | Apache-2.0 |
| Supertonic 3: the voice model itself | Supertone Inc. | [OpenRAIL-M](https://huggingface.co/Supertone/supertonic-3/blob/main/LICENSE). It forbids some uses, such as passing the voice off as a real person, and those rules must be passed on with it |

Not in the app, but fetched by it when you click "Get it" in Settings: [Ronin Quick](https://huggingface.co/Tejascodex001/ronin-quick-0.6b-GGUF), the small model that understands everyday words, Apache-2.0, made from [Qwen3 0.6B](https://huggingface.co/Qwen/Qwen3-0.6B) by the Qwen team, Apache-2.0, and [Holo 3.1 4B](https://huggingface.co/Hcompany/Holo-3.1-4B) by H Company, the model that finds things by their looks, Apache-2.0, in the [GGUF form](https://huggingface.co/mradermacher/Holo-3.1-4B-GGUF) made by mradermacher.

Also fetched only when you click "Get it": [Parakeet Ultra](https://huggingface.co/moondream/parakeet-ultra), which turns speech into text. Made by Moondream from [Parakeet TDT 0.6B v3](https://huggingface.co/nvidia/parakeet-tdt-0.6b-v3) by NVIDIA, both under [CC-BY-4.0](https://creativecommons.org/licenses/by/4.0/), in the smaller 8-bit form made by the k2-fsa team for sherpa-onnx. Ronin uses it as it is.

The `LICENSE` file that comes with the voice files is only about the code.

## In the Windows app

The line icons in `windows/src/art.rs` are from [Lucide](https://github.com/lucide-icons/lucide), some of them made by [Feather](https://github.com/feathericons/feather).

> ISC License. Copyright (c) Lucide Contributors.
>
> Permission to use, copy, modify, and/or distribute this software for any purpose with or without fee is hereby granted, provided that the above copyright notice and this permission notice appear in all copies.
>
> THE SOFTWARE IS PROVIDED "AS IS" AND THE AUTHOR DISCLAIMS ALL WARRANTIES WITH REGARD TO THIS SOFTWARE INCLUDING ALL IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS. IN NO EVENT SHALL THE AUTHOR BE LIABLE FOR ANY SPECIAL, DIRECT, INDIRECT, OR CONSEQUENTIAL DAMAGES OR ANY DAMAGES WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS, WHETHER IN AN ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION, ARISING OUT OF OR IN CONNECTION WITH THE USE OR PERFORMANCE OF THIS SOFTWARE.

The parts from Feather are under the MIT licence, Copyright (c) 2013-present Cole Bemis.
