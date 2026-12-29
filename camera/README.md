# Buddy Camera for Windows 11 x64

Buddy's virtual camera builds from this directory as a Rust host process and an in-process Media Foundation source DLL. The six operations from the Blood experiment are in src/pixels.rs. The source and host use Rust with the Windows APIs. The optional AI effects load the original ONNX Runtime 1.31.0 and OpenCV Zoo PPHumanSeg weights. No Blood library, Buddy C++ helper or C++ source build is required.

## Try the packaged build

Extract the [Buddy Work portable ZIP](../README.md) to a new folder. Open a terminal in `Buddy\camera` and run these commands. For a local build, use `camera\out` instead.

~~~powershell
.\BuddyCameraHost.exe --self-test-quality
.\BuddyCameraHost.exe --self-test-demand
.\BuddyCameraHost.exe --offline 1280 720 30 1
~~~

The first two commands run assertions and exit. The demand check loads the DLL next to the executable and drives two Media Foundation readers with synthetic frames. It exercises the actual COM factory, media source, stream, sample allocator, reader and named pipe. The last command starts an offline producer. Enter one command per line. Try `status`, `freeze`, `standby`, `resume`, then `stop`. These checks require no camera hardware, app installation or administrator rights. A preview command emits a large JSON reply with an encoded BMP.

For a local AI check, pass the path to a PNG or JPEG portrait with a visible person and background. This command writes three preview JSON files derived from the image.

~~~powershell
.\BuddyCameraHost.exe --self-test-background .\portrait.png .\previews
~~~

To repeat the timing test, extract the benchmark zip alongside the executable so the fixtures subdirectory is present. Choose an unused output filename.

~~~powershell
.\BuddyCameraHost.exe --benchmark .\fixtures .\my-run.csv
~~~

## What is included

* src/lib.rs, attributes.rs and stream.rs implement COM activation and registration, IMFMediaSourceEx, IMFMediaStream2, event queues, allocator control, sample tokens, fractional timestamps, bounded requests and black fallback.
* src/common.rs and transport.rs define Buddy's mode and frame header, an access-controlled local pipe and the on-demand connection handshake.
* src/host.rs, main.rs and input.rs provide the line protocol, camera modes, asynchronous Source Reader callbacks, displays, camera switching, session and persistent virtual outputs, freeze, standby, preview, and consumer demand.
* src/scene.rs and drawing.rs parse settings versions 1 through 4 and render images, names, logos, chroma key tables, picture-in-picture, presentation layout, and previews.
* src/pixels.rs implements scaling, mirroring, keying, tensor preparation, guided replacement, blur and mask history. src/onnx.rs binds directly to the pinned runtime's C API. Recheck the ABI when changing the runtime.

## Build

Use the Windows x64 MSVC Rust toolchain, MSVC linker and Windows SDK. The tested compiler was rustc 1.100.0. Cargo.lock pins Rust dependencies. The Windows build uses MSVC linking tools. The host and source DLL use static CRT linkage in the packaged build. Run these commands from `camera/` in a Windows x64 developer terminal.

~~~powershell
cargo test --locked --release
cargo rustc --locked --release --lib -- -C target-feature=+crt-static
cargo rustc --locked --release --bin BuddyCameraHost -- -C target-feature=+crt-static
~~~

The artifacts are in target\release. Put the verified ai directory from the binary package beside the host for AI tests. On systems that allow local scripts, scripts/build.ps1 automates both builds and prepares the pinned AI payload under out. The manual Cargo commands were tested on the development VM. The script entry point was not run there.

The optional `tests/buddy*-windows.mjs` scripts exercise compatibility with the older Electron app and require its external fixtures. The Rust app has its own [camera integration test](../native-rust/tests/camera_payload.rs).

## Integration and limitations

The executable accepts Buddy's --list, --list-all, --modes, --screens, --status, --preview, --run, --run-available, --remove-available and probe commands. It retains the original device identity, CLSID, configuration fields, helper filenames and installation destination. The `--status` installed flag reports whether the shared CLSID exists. It cannot identify which implementation is registered.

**Keep the trial separate from production.** Running `--install` requests elevation and updates the machine-wide Buddy Camera registration and Program Files payload. It can replace an existing installation. The offline checks above avoid that step. An ordinary virtual-camera run uses the registered source DLL, which could still be a previous build. The direct demand check explicitly selects this Rust DLL.

The registered Rust camera passed an external Media Foundation reader test on Windows 11, including input switching, freeze, standby, resume and picture-in-picture. A local video-only WebRTC call in Edge decoded 1280 × 720 at 29.9 fps. Both checks used generated inputs. Physical webcam and interactive screen capture still need device verification. The input image library can decode and scale differently from Windows Imaging Component. Byte equality applies to identical NV12 inputs.

## AI effects

The host still runs the same segmentation model on every frame. It groups contiguous areas where the mask is entirely on one side of the edge refinement band. It keeps full guided processing for uncertain areas. Blur reuses horizontally filtered rows and stores intermediate values as floats until the final rounding step. The motion check and connected components reuse storage between frames. The ONNX session uses up to four threads and a 300 µs spin budget with backoff. See the [ONNX threading guide](https://onnxruntime.ai/docs/performance/tune-performance/threading.html) for the runtime options.

Run the existing benchmark command against the original reference fixtures when comparing this revision. The benchmark verifies the input tensor and records differing output bytes for every measured frame. Check the tail of the frame-time distribution as well as the median. The historical timings in RESULTS.md predate this optimization.

See [PROTOCOL.md](PROTOCOL.md) for the command format and [RESULTS.md](RESULTS.md) for processing benchmarks. Follow the [Buddy packaging instructions](../native-rust/README.md#build-and-package-on-windows-x64) to update the hashes embedded in Buddy and stage a verified build.
