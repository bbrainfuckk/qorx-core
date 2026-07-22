# Qorx Core

Qorx Core keeps source material local, asks the bundled evidence kernel for a
small cited proof, and can pass that proof to a local model executable.

The public launcher has no networking code and never invokes a command shell.
The separately distributed Qorx Kernel is proprietary; its source is not part
of this repository.

## Build

```powershell
cargo build --release
cargo run --release -- self-test
```

The Windows release is statically linked to the C runtime, so the two Qorx
executables do not require a separate Visual C++ redistributable installation.

Place `qorx.exe` beside the separately supplied `qorx-kernel.exe`, then return
proof directly:

```powershell
qorx ask --root C:\research -- "What does the experiment conclude?"
```

Or point it at a local model program. Arguments are passed directly without a
shell. Qorx writes the prompt to the program's stdin unless an argument contains
the literal `{prompt}` placeholder.

```powershell
qorx ask --root C:\research `
  --llm-program C:\models\local-model.exe `
  --llm-arg --model --llm-arg C:\models\model.gguf `
  -- "What does the experiment conclude?"
```

`qorx shell` keeps the evidence kernel warm for repeated sub-millisecond
retrieval tests. It blocks on input while idle instead of polling.

## Reproduce in DataCamp

[`notebooks/Qorx_Core_DataCamp_CPU.ipynb`](notebooks/Qorx_Core_DataCamp_CPU.ipynb)
checks the Linux binaries, proof/refusal behavior, compact carrier, warm
retrieval, sampled idle CPU, and a pinned local SmolLM2 model on DataCamp CPU.
The observed reference run is recorded in
[`notebooks/DATACAMP-CPU-RESULTS-2026-07-22.json`](notebooks/DATACAMP-CPU-RESULTS-2026-07-22.json).

The required evaluation-binary archive is intentionally not committed: its
current license says not to redistribute it. Upload an authorized
`qorx-datalab-linux-x86_64.zip` beside the notebook before running it.

## Measurement boundary

- Binary size covers the Qorx executables, not the local model, model weights,
  user documents, or generated index state.
- Warm retrieval excludes initial indexing, process startup, and model
  generation.
- Handle reduction is `indexed tokens / carrier tokens`; dereferenced evidence
  reduction is reported separately. The two must never be presented as the
  same measurement.
- No universal reduction or latency claim is made; publish the generated
  benchmark output with the corpus, query set, hardware, and build hash.
- A local program can itself use a network. Qorx does not provide sockets or
  URLs, but software cannot prove that an arbitrary user-supplied executable is
  offline.

The public source is licensed under MPL-2.0. The Qorx Kernel is a separate work
distributed under its own offline-runtime terms.
