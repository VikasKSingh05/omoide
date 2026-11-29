# Benchmarks

These are local reference measurements, not release gates. The important release gates are the frozen native smoke and the real-GUI paste matrix in [RELEASE_CHECKLIST.md](RELEASE_CHECKLIST.md).

## Rust ranking evaluation

Command:

```powershell
cargo run -p omoide-core --bin eval_ranking
```

Recorded result on the development machine:

```text
corpus: 5000 clips
queries: 24
MRR@10: 1.0000
Recall@10: 1.0000
median query latency: 0.598 ms
misses: 0
```

The evaluator uses a fixed corpus and asserts ranking quality so future changes cannot silently erode the original behavior.

## Rust labelled relevance evaluation

Command:

```powershell
cargo run -p omoide-core --bin eval_relevance
```

Recorded result on the development machine:

```text
dataset: synthetic needle regression set
labels: synthetic
corpus: 5000 clips
queries: 24
MRR@10: 1.0000
Recall@10: 1.0000
median query latency: 1.386 ms
misses: 0
```

The checked-in labels in `crates/omoide-core/data/relevance.json` are generated from the v1 needle set, not human relevance judgments. The harness reports the label kind, supports a replacement JSON dataset as its first argument, and can be run with `--allow-misses` when evaluating a human-labelled set where some misses are expected.

## Rust 100k search benchmark

Command:

```powershell
cargo run -p omoide-core --release --bin bench_search
```

Recorded result on the development machine:

```text
indexed 100000 clips in 60.4 s
database size: 48.4 MB (484 B/clip)
"timeout"             median  31.31 ms  p95  33.63 ms  hits 20
"invoice"             median  32.32 ms  p95  35.26 ms  hits 20
"99381"               median   1.00 ms  p95   1.26 ms  hits 1
"deploy error"        median   3.01 ms  p95   3.57 ms  hits 0
"chrome"              median   0.41 ms  p95   0.56 ms  hits 0
"CUDA out of memory"  median  58.34 ms  p95  60.76 ms  hits 20
"https://example.com" median  46.71 ms  p95  64.56 ms  hits 20
"last week"           median   0.49 ms  p95   0.59 ms  hits 0
```

The benchmark uses the same 100k synthetic corpus and query list as the v1 script. The trigram `LIKE` path only adds `ESCAPE` when the query contains a LIKE metacharacter, preserving SQLite's trigram index optimization for ordinary rare-substring searches.

## OCR spike

`crates/omoide-windows/examples/ocr_spike.rs` reads a PNG and prints `Windows.Media.Ocr` output. A synthetic 900×160 image containing `deploy timeout 404` was recognized exactly, with a warm process elapsed time of 108 ms. The bundled ONNX fallback was not needed and was deliberately not added.

## Legacy v1 baseline

The Python v1 baseline is retained here for continuity when comparing the rewrite:

| Measurement | v1 result |
| --- | --- |
| 100k-clip index build | ~30 s |
| 100k-clip database size | 48.4 MB (484 B/clip) |
| `timeout` query | 18.0 ms median, 29.5 ms p95 |
| rare substring `99381` | 0.24 ms median |
| OCR warm 1080p | 241 ms median; first call ~1.3 s |
| Python test suite | 33 passed |
| Ranking eval | MRR@10 1.0, Recall@10 1.0, 0 misses |

The Rust implementation preserves the same schema and ranking formula, so the legacy numbers remain a meaningful comparison point.
