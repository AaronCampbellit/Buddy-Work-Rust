# Buddy Camera in Rust

The Rust host and media source passed the two-reader Media Foundation test without installing a camera. The largest useful improvement was in a scene with a differently sized camera input, mirroring and a 30% picture-in-picture overlay. A same-size single feed bypasses that full-frame scaling step. Green screen favored Blood. The AI effects remained over 33.33 ms per frame on this VM.

The tables show median elapsed milliseconds. Lower is faster. The final column gives the change in processing time from Blood to Rust. The tuned C++ control uses optimized mirroring, scaling or model preprocessing where applicable. It retains Buddy’s original AI compositor. A dash means there was no separate tuned implementation.

## 1080p

| Task | Original C++ | Tuned C++ | Blood | Rust | Rust vs Blood |
|---|---:|---:|---:|---:|---:|
| Resize, mirror and inset | 101.92 | 32.68 | 31.30 | 19.93 | -36.3% |
| Mirror | 1.16 | 0.50 | 1.03 | 0.46 | -55.3% |
| 30% inset | 8.36 | 2.73 | 2.61 | 1.67 | -35.8% |
| Fit to 960 × 540 | 23.82 | 7.67 | 7.30 | 4.42 | -39.5% |
| Green screen | 8.60 | — | 6.73 | 7.44 | +10.6% |
| Prepare model input | 8.36 | 4.28 | 7.20 | 3.73 | -48.2% |
| Replacement with saved mask | 14.62 | — | 12.28 | 11.73 | -4.5% |
| Blur with saved mask | 25.33 | — | 29.09 | 25.57 | -12.1% |
| Full AI replacement | 48.09 | 43.94 | 44.87 | 42.10 | -6.2% |
| Full AI blur | 59.42 | 55.25 | 62.52 | 56.20 | -10.1% |

Rust finished the combined scene within 33.33 ms in 107 of 108 measurements. Its 95th percentile was 23.05 ms. Blood finished within budget in 86 of 108. Including the two interrupted or unusually slow runs, the scene medians were 20.09 ms in Rust and 31.37 ms in Blood.

## 720p

| Task | Original C++ | Tuned C++ | Blood | Rust | Rust vs Blood |
|---|---:|---:|---:|---:|---:|
| Resize, mirror and inset | 45.68 | 14.73 | 14.32 | 8.88 | -38.0% |
| Mirror | 0.37 | 0.11 | 0.23 | 0.10 | -54.3% |
| 30% inset | 3.79 | 1.28 | 1.22 | 0.73 | -40.1% |
| Fit to 960 × 540 | 23.31 | 7.49 | 7.08 | 4.43 | -37.4% |
| Green screen | 3.81 | — | 3.03 | 3.34 | +10.2% |
| Prepare model input | 8.08 | 3.99 | 6.78 | 3.47 | -48.9% |
| Replacement with saved mask | 6.47 | — | 5.46 | 5.18 | -5.1% |
| Blur with saved mask | 11.21 | — | 12.91 | 11.35 | -12.1% |
| Full AI replacement | 40.73 | 36.51 | 38.36 | 35.09 | -8.5% |
| Full AI blur | 46.25 | 41.70 | 45.48 | 41.07 | -9.7% |

Rust finished the combined scene within 33.33 ms in 108 of 108 measurements. Its 95th percentile was 9.41 ms. Blood finished within budget in 108 of 108. Including the two interrupted or unusually slow runs, the scene medians were 8.96 ms in Rust and 14.53 ms in Blood.

## Reading the results

The same Windows 11 x64 VM ran the reference host and the Rust executable in separate runs. The reference harness rotates C++ and Blood within a run. Each test discards six warm-up cycles and records 36. The primary table uses three runs per implementation. The third baseline overlapped compilation, and the first Rust release run had large VM scheduling stalls. Those two whole runs appear in the archive’s all-runs.csv for sensitivity analysis. The experiment archive includes the raw CSVs. The earlier rust-first, rust-second and host CSVs are exploratory builds excluded from both tables. Small differences can reflect VM noise, compiler choices or implementation details.

The harness used the same NV12 buffers from the [NASA astronaut fixture distributed by scikit-image](https://scikit-image.org/docs/stable/api/skimage.data.html#skimage.data.astronaut). The standard builds used Rust release mode, Blood 0.0.26 release, MSVC /O2 and the same ONNX Runtime 1.31.0 CPU model with two intra-op threads. The guide and tensor comparisons passed. All measured output buffers matched the reference. The benchmark omits input copies, image decoding, capture, pipe transfer and display. Independent decoding through the Rust image library can produce different pixels from Windows Imaging Component.

The two-reader test exercised the new DLL directly with synthetic frames through the Rust host. It covered demand, camera-off, preview, freeze, restart, non-black samples and rational timestamps. Eight unit tests and one process-level command test passed. AI checks used a saved portrait. These benchmark numbers exclude device and network costs. The subsequent Windows registration and local WebRTC checks are described in README.md.

