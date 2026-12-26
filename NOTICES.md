# Parts made by others

These are not in this repo. `app/get-parts.sh` fetches them, and `app/build.sh` puts them into the app. Whoever passes a built Ronin on has to pass these notices on too.

| Part | Made by | Licence |
| --- | --- | --- |
| [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) 2.0.4, runs the built-in voice | The k2-fsa team | Apache-2.0 |
| [ONNX Runtime](https://github.com/microsoft/onnxruntime) 1.28.0 | Microsoft | MIT |
| [llama.cpp](https://github.com/ggml-org/llama.cpp) b13710, runs the small model | The ggml authors | MIT |
| [Supertonic 3](https://huggingface.co/Supertone/supertonic-3), the built-in voice: its code | Supertone Inc. | MIT |
| Supertonic 3: the voice model itself | Supertone Inc. | [OpenRAIL-M](https://huggingface.co/Supertone/supertonic-3/blob/main/LICENSE). It forbids some uses, such as passing the voice off as a real person, and those rules must be passed on with it |

Not in the app, but fetched by it when you click "Get it" in Settings: [d3-lite](https://huggingface.co/ggml-org/vllm-d3-lite-GGUF), the small model that understands everyday words, Apache-2.0, and [Holo 3.1 4B](https://huggingface.co/Hcompany/Holo-3.1-4B) by H Company, the model that finds things by their looks, Apache-2.0, in the [GGUF form](https://huggingface.co/mradermacher/Holo-3.1-4B-GGUF) made by mradermacher.

The `LICENSE` file that comes with the voice files is only about the code.
