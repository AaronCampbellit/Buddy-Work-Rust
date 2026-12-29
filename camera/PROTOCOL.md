# Buddy Camera — Windows preview

A small Windows 11 Media Foundation virtual camera with scenes, live input switching, overlays, picture-in-picture, freeze, person blur/replacement, chroma-key backgrounds, and editable standby screens, developed independently of Buddy. Buddy controls it through a line-oriented child-process protocol. macOS is a future adapter.

See [the Rust build guide](README.md) for compilation and installation.

## Freeze, background, and standby

Buddy's **Devices → Camera → Virtual camera → Background & standby** editor provides:

- Freeze/resume of the complete composited picture. Background edits do not alter an already frozen image; resume to see them.
- **Background mode** offers Off, Blur background, Replace background without a green screen, and Green screen. Blur needs no uploaded image; replacement and green screen use an uploaded PNG/JPEG with fill/crop or fit. Green screen retains screen color, tolerance, softness, and spill reduction.
- A dedicated Standby button that replaces video with a separately uploaded image and/or editable text, background color, and text color. Resume live returns to the camera. Standby also replaces stale/failed capture while the helper remains connected; if the helper itself exits, the source falls back to black.
- Local persistence of image copies and settings. Images are saved on upload; other edits use Apply changes. Uploads are limited to 20 MB and 40 megapixels to bound image decoding. These limits do not cap camera resolution or FPS. Animated backgrounds are not implemented.

Standby changes only video, not microphone audio. Capture continues during freeze and standby so returning live is immediate. Other apps can briefly drain buffered frames on transitions.

The Rust image library decodes and scales uploaded images once per edit, and GDI renders standby text at the selected output dimensions. Green screen blends NV12 chroma/luma using a precomputed key lookup table. BT.601/BT.709 and full/limited range follow the mode metadata; unspecified matrix/range uses conventional SD/HD and limited-range defaults. Spill reduction desaturates the transition edge.

Person effects run locally in the helper using a 192×192 RGB segmentation input and NV12 composition. The input reduction uses stratified bilinear samples rather than nearest pixels. Tiny disconnected mask specks are removed; stable regions receive bounded temporal smoothing, while motion, large confidence changes, and history older than 150 ms use the current frame. History belongs to each applied/draft composition independently. Luma-guided mask enlargement and a narrower confidence feather reduce translucent room edges. These refinements do not make the model infallible. Blur uses a reduced-frame Gaussian approximation. Overlays and PiP compose afterward, so text, logos, and shared displays are not blurred. Only enabled person effects load the runtime/model; effects-off and green screen do not. ORT telemetry is disabled through its environment API, and inference uses the bundled files without network requests. Model/session memory is released when no applied or draft scene uses it. Unsupported/missing model/runtime data rejects an edit before replacing the applied scene. Runtime inference failures retain standby output with an error, rather than exposing an unprocessed frame. Saved legacy effects default to green screen; protocol versions 1–3 remain readable and version 4 appends the background mode.

Edges around hair, motion, and hands depend on lighting and the model; this is not a privacy guarantee. Frame rate depends on the device and effects. Turn preview off or select 720p if 1080p processing stutters. Run `out/BuddyCameraHost.exe --self-test-background <person-image> <work-output-directory> [physical-camera-id native-mode-index]` for composition invariants, sample-image outputs, and timed processing. Physical-test pixels are not saved. Manual `--run` also accepts a final friendly-name argument after its config file for isolated consumers; use a distinct name/ID when a production camera is active.

## Scenes, switching, overlays, and picture-in-picture

Buddy adds three expandable editors alongside Background & standby, without adding hotkeys:

- **Saved scenes** stores the primary camera/native-mode choice, effects, uploaded assets, overlays, and second source. Apply edits, give the scene a name, then Save new scene. Load, Update, and Delete operate locally. Scene assets survive replacement/removal in another scene. Loading while stopped does not start capture; unavailable cameras or invalid assets leave the running scene intact.
- **Input camera** remains selectable during output. The replacement is opened and must deliver a frame before the swap. The virtual device and connected consumers remain active. A failed switch keeps the old input. Freeze holds the complete picture across a switch until Resume live.
- **Name & logo overlays** adds an editable name/caption plate with text/background colors, a PNG/JPEG logo, corner placement, and logo sizing. PNG alpha is preserved. Overlays sit above the composed picture.
- **Picture-in-picture** uses a second/document camera or a selected full display. Choose an inset or presentation layout (second source fills the canvas; primary camera is inset), corner, and size. Displays require the interactive Windows desktop; SSH/session-zero capture is unavailable. Protected content can be blank. This preview captures full displays, without audio or a separate cursor overlay; window-only capture is not implemented. A scene using a display is labeled before loading, and applying display settings uses **Apply & share display**.

The primary camera's initial native format sets the output canvas and clock. Switching to a different camera fits its native picture into that existing canvas, preserving aspect ratio. Changing the advertised output dimensions/frame rate requires stopping and starting output. A second camera uses its native default mode. Standby replaces the entire composition. Capture continues during freeze/standby, including an enabled display source.

Each camera has an asynchronous Source Reader and independent input worker, so replacing one does not block the compositor on an outstanding synchronous read. Inputs are checked before effects and sources are swapped together. Display capture uses Windows GDI; scaling/compositing are CPU-based in this small preview.

## Resolution and frame rate

There is no 720p/30 ceiling or fixed list of product resolutions. The input camera's native media types supply width, height, and rational frame rate, including 60000/1001. Camera default uses the current/default mode reported by Media Foundation. The requested mode is read back after configuration; mismatches fail explicitly.

Each output session advertises its selected input mode as NV12. Stop and restart output to change modes so consumers can renegotiate. Native compressed modes such as MJPEG are decoded by Windows where the installed transforms support them. Modes need even dimensions for NV12 and must fit Windows media-buffer limits. These are format/resource checks, not a product resolution/FPS cap. The effects pipeline accepts SDR BT.601/BT.709. HDR/high-bit-depth and interlaced conversion are not certified by this preview.

A caller may resize, reduce frame rate, or compress video after capture. Supporting a format does not guarantee sustained throughput on every machine. This first implementation copies CPU frames through a local named pipe; GPU/shared-memory optimization can be added without changing Buddy's control protocol.

## Transport

Transport endpoints are unique per producer and limited to its user, Local Service, and Local System. Remote pipe clients are rejected. Frame Server opens the producer pipe with identification-only impersonation privileges. A disconnected producer produces black fallback frames; a capture error is reported to Buddy. Freeze holds only a valid captured frame, in memory.

The implementation targets Windows 11 x64. Windows ARM64/x86, macOS, and Windows 10 are not part of this build.

## CLI and tests

```text
BuddyCameraHost.exe --status
BuddyCameraHost.exe --list
BuddyCameraHost.exe --screens
BuddyCameraHost.exe --modes "device symbolic link"
BuddyCameraHost.exe --run "device symbolic link" -1
```

Use the returned mode index instead of `-1` for an explicit format. While running, send `status`, `freeze`, `resume`, `standby`, or `stop` followed by a newline to stdin. Responses are one JSON object per line. EOF stops output. Do not run multiple producers with the same output name concurrently.

`--test width height numerator denominator` supplies generated video. `--test-input` creates a separately named synthetic input to exercise the Source Reader capture path. These fixtures do not replace physical-camera validation.

`node tests/pipeline.mjs` checks generated-video live/freeze/resume at 640×480/30, 1920×1080/59.94, 3840×2160/60, and 1920×1080/120, including byte counts and advancing sample timestamps. It also exercises enumeration and passthrough using the synthetic input. Its shared-reader check uses the Windows 11 24H2 sharing attribute; two default controlling readers cannot simultaneously own a camera.

The Buddy Electron acceptance script is `tests/buddy-windows.mjs`; pass the VM test root as its first argument. It expects the isolated `buddy-test` app and an extracted `electron-runtime` inside that root on the VM. It drives the actual UI and validates live/frozen pixels using a separate native consumer.

`node --experimental-transform-types tests/service-windows.mjs <VM-test-root>` checks the actual native service protocol and immediate stop/start cycles using the same isolated app layout. The `buddy-test/electron` directory must contain the integration's service TypeScript source.

`node tests/effects-windows.mjs` verifies output pixels from a generated green-screen input through Source Reader: keying, foreground preservation, fit/crop, freeze, standby uploads/text, invalid-edit rollback, and timestamp continuity. `node tests/buddy-effects-windows.mjs <VM-test-root>` exercises real Buddy uploads, live screen edits, and persistence across an app restart.

Native integrations can pass a configuration file as an optional argument to `--run` (`--run <device> <mode-index> <config-path>`), or send `effects "<config-path>"` on stdin. The UTF-8 file contains version `1`, enabled (0/1), tolerance, softness, spill, RGB key integer, background fit (0 cover/1 contain), standby fit, standby RGB color, text RGB color, then three C++ `std::quoted` strings: background path, standby path, title. Apply is atomic; invalid settings leave the previous scene in place.

Version `2` retains those fields, then appends: name enabled, name corner, name text RGB, name background RGB, quoted name text; logo enabled, logo corner, logo percent, quoted logo path; PiP enabled, screen flag (0 camera/1 display), native mode index, inset corner, inset percent, layout (0 inset/1 presentation), quoted source ID. Corners are 0 top-left, 1 top-right, 2 bottom-left, 3 bottom-right. Send `switch "<device-id>" <mode-index> ["<config-path>"]` to atomically change input and optionally load a scene. Version 1 remains accepted.

`node tests/scenes-windows.mjs` holds one consumer open through native-format camera switches, invalid-switch rollback, both PiP layouts, name overlays, freeze/switch/resume, and display sharing. `node tests/buddy-scenes-windows.mjs <VM-test-root>` drives the real Buddy UI and checks output pixels, transparent logo upload, saved-scene persistence/update/delete, display sharing, and stable WebRTC device identity. Run these display tests as the signed-in interactive user. Both synthetic input commands accept an optional name after the frame-rate denominator to create distinct test cameras.

Before release, test a physical USB webcam (including compressed formats), camera unplug/replug, sleep/wake, and actual calls in Teams/Zoom and browser WebRTC. Sign the distributable binaries through Buddy's normal release process. This is a development preview, not yet a calling-app compatibility certification.

## Uninstall

Stop output and quit Buddy. From an elevated PowerShell prompt, find the registered DLL at `HKLM:\Software\Classes\CLSID\{92449F29-F0C0-48FA-A725-5F51EB1D9486}\InprocServer32` and run `regsvr32 /u` on that exact DLL. No persistent camera devices are intentionally retained. The source files can remain for rollback or be removed after Windows releases them.

## References

- [Microsoft virtual camera API](https://learn.microsoft.com/en-us/windows/win32/api/mfvirtualcamera/nf-mfvirtualcamera-mfcreatevirtualcamera)
- [Frame Server custom media sources](https://learn.microsoft.com/en-us/windows-hardware/drivers/stream/frame-server-custom-media-source)
- [Windows image scaling](https://learn.microsoft.com/en-us/windows/win32/wic/-wic-bitmapsources-howto-scale)
- [Windows YUV color formats](https://learn.microsoft.com/en-us/windows/win32/medfound/recommended-8-bit-yuv-formats-for-video-rendering)
- [Camera sharing mode](https://learn.microsoft.com/en-us/windows/win32/medfound/mf-devsource-attribute-frameserver-share-mode)

The upstream research checkout in `upstream/` is ignored and is not part of this implementation or its distributable.


## Draft preview and readable composition

The host supports private draft rendering through `preview-draft "config-file" 0` (live scene) or `1` (standby), and `preview-clear` releases preview-only inputs. Draft effects reuse the same compositor as live output without replacing applied effects or published pixels. `--preview config-file 0|1` renders a scene while output is off, without registering a virtual camera or opening the primary webcam. Preview frames are bounded 960x540 BMP data URLs (under 3 MiB); they are memory-only unless an explicit test saves a generated fixture.

Version 3 effect files add camera-only and whole-output mirror flags after the version 2 fields. Camera mirroring happens before backgrounds, PiP, and overlays; whole-output mirroring includes text and standby. Versions 1 and 2 keep both disabled. A calling app can independently mirror its self-view.

Display capture uses physical pixels with per-monitor DPI awareness, and resizing uses bilinear sampling rather than nearest-neighbor decimation. Text is rendered at output resolution without the heavy shadow previously applied to small name plates. Choose a native HD format for readable overlays and use the presentation layout when display text needs the full output canvas. An inset necessarily reduces the readable display area.

Name plates measure the rendered glyphs and add consistent padding instead of occupying a fixed share of the canvas. Short captions retain the normal text size; captions wider than the frame are measured again with a smaller font until the full line fits. `tests/name-plate-windows.mjs` checks rendered bounds, proportional glyph widths, normal-caption height, all four corners, and fitted long-caption limits using generated offline previews. `--self-test-quality` checks full text bounds at 360p, 720p, and 1080p, matte speck cleanup, separate-hand retention, static confidence stabilization, immediate motion/departure handling, expired history, and luma-guided edges without opening a webcam or registering a device.

`preview-camera` reads a paused, unprocessed input snapshot for the app's green-screen eyedropper. It neither starts physical capture nor changes output/draft settings; an existing recent live/frozen input is required. The app lets users sample a pixel or enter a six-digit hex color, retaining the preview-before-Apply workflow. As with output previews, snapshots are memory-only.

`tests/draft-preview-windows.mjs` verifies high-resolution previews, mirror direction, isolation from an independent output consumer, and exact standby preview/application matching. Existing preview concurrency and continuous-consumer scene/display checks remain applicable.


## Persistent availability and capture on demand

`--run-available deviceId nativeIndex width height fpsNumerator fpsDenominator effectsFile cameraEnabled(0|1)` creates the current-user, system-lifetime Buddy Camera entry with a stable per-user secured pipe. Registration does not open either input. Media stream Start (protocol byte 2) acquires a demand lease; Stop, pause, shutdown, disconnect, and stalled-client expiry release it. Frames (byte 1) also recover a lost connection. Windows Frame Server can combine clients into one shared source; its last stream Stop releases capture. The host releases both primary and PiP inputs when the final demand ends and discards frozen/camera pixels between unrelated sessions.

Live Buddy preview is an explicit local consumer and is released by `preview-clear`. `camera-off` releases capture while retaining the device and standby output; `camera-on` allows subsequent demand. Standby releases physical capture in this mode. `detach` or EOF stops the helper but retains the device entry; `stop` removes it. `--remove-available` removes the current-user entry even after the helper exits. Buddy must be running to provide live video; this feature installs no user-session broker or startup service.

The output mode is supplied before capture and remains fixed while registered. Input frames are fitted to it; select the desired native input format before enabling availability. Both binaries must be installed together. After changing the source DLL, Windows Camera Frame Server can retain the previous module until camera apps are closed and the camera server is refreshed (or Windows restarts). Run acceptance in a clear camera window.

Acceptance: `--self-test-demand [physicalDeviceId]` exercises the packaged COM source without device registration, including two sources and Stop while the source object remains alive. `node tests/on-demand-windows.mjs out/BuddyCameraHost.exe work/on-demand-qa [--physical]` checks Windows enumeration without capture, shared clients, client crashes, camera-off, preview demand, helper exit/restart, cold removal, and fresh sessions. Physical acceptance uses the connected Dell at a native 1080p30 format and saves no camera images. `--list-all` and `--probe-watch deviceId sampleCount` are diagnostic commands; ordinary `--list` continues excluding Buddy outputs.
