# Buddy

Buddy.exe implements the work edition with Win32 controls, native Windows services, local OCR, and an independent per-user profile. It can run alongside the Electron and WebView2 editions. The camera studio uses the [Rust camera host and Windows source](../camera/README.md) in this repository. The Rust app does not use Electron, a WebView2 browser process, or Microsoft Graph. Zen browser integration is excluded.

## Features and access

| Feature | Windows or external access |
| --- | --- |
| Compact island, tray, settings and display placement | Uses a per-session hotkey, display information, and foreground window information for fullscreen and app exclusions. Optional startup writes the current user's Run entry. |
| Taskbar placement | Optional. Settings → Island → Placement → taskbar shows the compact island as a pill inside the Windows 11 taskbar. Hovering or clicking it opens the island from the taskbar edge. Windows has no supported API for this, so Buddy adds its own child window to the taskbar on a separate thread and reads the taskbar button positions through UI Automation. It changes no taskbar settings and injects no code. Side widgets stand on the taskbar at the right side of the screen while the island is closed. The pill sits beside the notification area, or moves to the left side when there is no room for it there. When neither side has space, or the taskbar is vertical or missing on the selected display, the pill is removed until space returns. The notification icon and the keyboard shortcut still open the island, from the notification area corner instead of the top of the screen. |
| Agent Mode blackout | While active, hides the system cursor, registers Ctrl+Alt+B, and requests that the computer and displays stay awake. A temporary mouse hook consumes physical left clicks to detect a double-click. Windows-marked injected input passes through. Compatible capture tools can still see the unlocked desktop. |
| Home | Choose individual Quick Access items and clipboard pins in Settings. Home stores selection fingerprints in the local profile. The calendar card uses the in-memory Outlook schedule. |
| Notes, reminders, Pomodoro, stopwatch, laps and widgets | Stores notes and settings with Windows current-user data protection. Reminders use the local tray. |
| Quick Access, file shelf and Downloads | Reads the signed-in user's Downloads directory and the files or folders they add. Shelf copies are ordinary files in the selected storage location. Optional manual and automatic link backups store website names and complete URLs there in plain-text JSON. Restore adds missing HTTP and HTTPS links without opening them. Opening saved items uses their associated Windows app. |
| Clipboard history, image markup and OCR | Reads the Windows clipboard while services are active. Protected profile files hold retained text and images. Image annotations, exports and Latin-script OCR run locally. Opening or copying a selection is a user action. |
| Media and notifications | Reads compatible Windows media sessions and sends playback controls. Reading other apps’ notifications requires Windows notification access and user consent. The MSIX declares the listener and media capabilities. |
| Audio, camera controls and virtual camera studio | Enumerates endpoints and attached devices. Preview opens the selected camera. Output, screen sharing and virtual camera installation have explicit actions. Camera component registration can require Windows administrator approval. |
| Optional AI Rewrite | Clipboard text and link drafts open in a local text editor by default. Settings offers an editor choice when Buddy finds the Codex CLI. A user-initiated rewrite sends the text through a separately installed Codex CLI. It uses a dedicated Buddy sign-in and working directory. The app can be used without signing in. |
| Classic Outlook calendar | Opt in under Settings → General. Calendar and the optional Home agenda use a Rust worker in Buddy.exe to read the default calendar through the running Classic Outlook COM object. The worker never starts or closes Outlook. Buddy cancels the worker after 30 seconds or when the request is dropped. It caches up to 600 events in a six-week window in memory, including recurring and multiday events. Calendar reuses the snapshot across tab switches for five minutes. A session lock, disabling Calendar or resetting settings clears it. The initial read includes descriptions for the selected day. Opening other events loads descriptions for that day on demand, up to 16,384 characters each. Choose the default view in General. Week lists appointments vertically with a divider between days. General accepts two independent full dates for an inclusive fiscal range. Week numbers use local Monday rows, with ISO numbering when no range is set. Year draws a local 4–4–5 period grid for 52 or 53 complete Monday–Sunday weeks and adds the extra week to period one. No Graph or Entra app credentials are needed. Outlook policy can restrict access. Only user-selected HTTP or HTTPS links open externally. |
| Diagnostics and updates | Records local process counters. Buddy checks GitHub releases at 9 AM and 1 PM Windows local time and on Check now. It catches up once for a missed check that day. The encrypted profile stores the last scheduled check and whether a newer release was found for this build. A red dot marks Settings until Buddy is current. Matching beta builds can also see a newer preview with an uploaded installer. If the API fails, the public Atom feed supplies versioned releases and the release's checksums.sha256 supplies the installer digest. Download installer enforces a 128 MiB limit and verifies the SHA-256 digest and any published API size before saving to Downloads. Show in folder reveals the file for manual installation. Releases without a usable digest or installer use the browser. Set `BUDDY_UPDATE_MANIFEST_URL` to use a custom HTTPS JSON manifest with `version` and `url` fields. |

In Notes, select a note and choose **Show as widget**, or choose the note in the Widgets picker. Its title and body stay editable beside the compact island. Use Ctrl+V, Shift+Insert, or right-click and choose Paste. Pasted text uses the note’s font, size, and theme colors in both editors. Emphasis, lists, and web links carry over. Ctrl+Backspace deletes the previous word and Ctrl+Delete deletes the next word. Pasted clipboard images appear inline at the caret and keep their position after reopening. Use the widget header’s **×** to save pending edits and turn it off. Schedule or remove reminders next to the title in Notes. Ctrl+click an HTTP or HTTPS link to open it, or select its URL and press Ctrl+Enter. Changes appear in the same note in the Notes workspace.

The EXE installer uses current-user privileges. The packaged desktop app runs with the signed-in user's file access. The MSIX declares runFullTrust, webcam, globalMediaControl and userNotificationListener. A managed Windows deployment needs a signed package from a trusted publisher. Buddy uses its own profile under LocalAppData, separate from the other editions.

## Testing the Classic Outlook reader

Run `build.cmd test --release --locked --bin BuddyRust ui::calendar` for the in-process COM fixture, civil date, and calendar tests. The fixture supplies synthetic appointments through IDispatch. It checks sort order, recurrence expansion requests, local time boundaries, result limits, Unicode, and description access without connecting to a mailbox.

On a development machine with Classic Outlook closed, run `build.cmd test --release --locked --test outlook_worker -- --include-ignored` to exercise the real worker process. The missing-profile test expects exit code 2 and an empty response. Invalid dates and windows return 3. For a live check, use the normal app profile, open Classic Outlook, enable the calendar and compare the week and month views with the default calendar. Confirm that an all-day series ends on the expected date, selecting another day loads descriptions, and disabling the feature clears the results.

## Build and package on Windows x64

The build uses an installed MSVC Rust toolchain, Visual Studio C++ build tools, and Windows SDK. Packaging also uses Node.js, NSIS and the SDK MakeAppx tool. Build helpers are developer dependencies.

Start in the repository root in a Windows x64 developer PowerShell session with Cargo on PATH. Use a new output directory. The first command builds the camera, verifies its AI dependencies and updates Buddy's tracked camera hashes. Review those changes before building the app. Local builds can produce different hashes even with the same source.

```powershell
.\camera\scripts\build.ps1 -UpdateBuddyManifest
git diff -- native-rust/src/devices/component-manifest.json
Set-Location native-rust
.\build.cmd build --release --locked
.\build.cmd test --release --locked
node package.mjs "C:\staging\buddy-native-release"
```

The packager reads `camera/out` from the repository root by default. To reuse the published camera with the original tracked hashes, skip the camera build and pass the extracted directory as the second argument to `node package.mjs`, for example `"C:\staging\Buddy\camera"`. The packager checks the camera files against the tracked hashes and checks that Buddy.exe contains those hashes. Buddy repeats the file checks before installation.

To test camera packaging from `native-rust`, set `$env:BUDDY_TEST_PAYLOAD` to the full path of an extracted `Buddy` directory that matches the tracked hashes. Run `node --test tests/package-camera.test.mjs`. The test verifies the packaged files and checks rejection of a stale application, mismatched hashes, modified binaries and missing files.

Packaging includes the OCR models and third-party notices and outputs a per-user installer, portable ZIP, unsigned MSIX and unpacked payload. For offline OCR model staging, set BUDDY_OCR_MODELS to a directory containing the two matching ONNX files. BUDDY_NSIS_PATH and BUDDY_MAKEAPPX can point to existing compilers. BUDDY_MSIX_PUBLISHER sets the intended certificate subject before packaging.

To test the installed camera on a Windows 11 development machine, close camera clients and use a matching installation. Build with `build.cmd test --release --locked --test camera_payload --no-run`. Copy the reported test executable into a new test directory as `camera_payload.exe` and place the packaged `camera` folder beside it. Run `camera_payload.exe --include-ignored`. This exercises the actual helper protocol with a generated input, checks the installed host against the package, and tests two readers, previews and camera controls. Verify the registered DLL separately because the two-reader test loads the packaged DLL directly.

The optional CLI adapter test uses the synthetic FakeRewrite.cs fixture compiled as codex.exe in an empty directory. Set BUDDY_FAKE_CLI_DIR to that directory, then use `build.cmd test --release --locked isolated_rewrite_with_standin -- --ignored --test-threads=1`. This test makes no provider requests.

Windows notification listener requirements are described in [Microsoft's notification listener documentation](https://learn.microsoft.com/en-us/windows/apps/develop/notifications/app-notifications/notification-listener).
