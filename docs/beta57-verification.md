# Buddy beta.57 on Windows 11

The beta.57 Buddy.exe SHA-256 was `021c55cc30c000b460b5e7ea230e088f4cbc1492b8e0dcef52e7f30cb9bb29e9`. The test used the published beta.56 executable and the same beta.57 executable shipped in the installer, portable ZIP, and MSIX. Separate encrypted profiles exercised 100 physical tab switches and 20 island open, close, and reversal cycles on the Windows 11 VM.

## Panel scores

Three reviewers rated four categories using the original five-point scale. Four means good with minor gaps. The equally weighted beta.57 score was **4.0/5**, up from 3.5/5 in the previous scored panel for beta.54. Beta.56 supplied the measured comparison for this release. [Earlier panel](quality-review.md)

| Category | Score | Reason |
|---|---:|---|
| Speed | 4/5 | Warm tabs met the 250 ms p95 goal on both profiles. The large profile missed the 150 ms median goal by 15 ms. Its first Clipboard visit still took 1.17 seconds. |
| Efficiency | 4/5 | Compact private memory was 7.16 MiB. Opening the first note used 7.35 MiB, up from 6.21 MiB on beta.56. Idle CPU and power were unmeasured. |
| Fluidity | 4/5 | All 20 reversals worked. None of 340 measured moving-frame gaps exceeded 100 ms. The measured opening p95 of 76 ms remains above the 33 ms goal. |
| Interaction and readability | 4/5 | All ten pinned-note edit and Undo checks passed. The complete timestamp and formatted heading were legible. The empty “Search notes” prompt remains faint at 2.09:1 against the dark field. |

## Measured results

| Navigation | Beta.56 | Beta.57 |
|---|---:|---:|
| Small profile, warm median / p95 | 241 / 329 ms | 139 / 176 ms |
| Large profile, warm median / p95 | 242 / 682 ms | 165 / 220 ms |
| Large profile, return to Clipboard, median | 679 ms | 212 ms |
| Large profile, return to Notes, median | 188 ms | 168 ms |
| First visit to Widgets, large profile | 2.87 seconds | 0.60 seconds |

The large profile contained 1,000 notes and 27 clipboard entries, including 25 images. The small profile had three notes and three clipboard entries. Each warm result used 45 switches per profile or nine returns to a particular page. Timings run from mouse release to the first settled destination. The panel targets were 150 ms median and 250 ms p95.

| Visible frame intervals, median / p95 | Beta.56 | Beta.57 |
|---|---:|---:|
| Open | 127 / 264 ms | 37 / 76 ms |
| Close | 47 / 84 ms | 32 / 60 ms |
| Reverse | 48 / 130 ms | 32 / 62 ms |

The desktop sampler measured changes to the island outline on a single scanline, using Windows desktop presentation timestamps. The moving interval starts after the silhouette leaves its resting width. An earlier report included time at rest in the opening interval. The click-to-first-visible-change median / p95 was 231 / 256 ms on beta.56 and 148 / 208 ms on beta.57. The moving-frame p95 target was 33 ms. For context, a standalone control resized a plain solid Windows rectangle 300 times in five seconds. The same asynchronous desktop sampler observed 138 width changes, with a 32 ms median and 64 ms p95 interval. This limits what the VM recording can establish about physical display smoothness.

All 100 switches reached the requested workspace. At the 0.5% body-area threshold, 0 switches showed an intermediate frame and 0 showed an incorrect active tab. At 0.2%, 0 switches registered a body difference. Beta.56 had a 19 ms active-tab mismatch in one switch. The top-left 200 × 140 pixels stayed unchanged during the first eight seconds of the walkthrough, including the four-second mark. The window-event log also recorded zero new Buddy windows in that corner. All 20 sampled reversals returned to the expanded island.

The captured Notes editor showed the complete timestamp. The pasted “Map palette” heading measured 4.54:1 against the dark editor, up from 2.34:1 in beta.56.

The signed-in Widgets test opened the note dropdown with the mouse. End and Enter selected the last of 1,001 choices. Its scrollbar remained dark, including the nonclient area drawn by Windows. The captured closed and open states also passed the native render test.

![The dark note picker with its Windows scrollbar](screenshots/widget-note-picker.png)

The first Quick Access visit on the large profile took 739 ms, versus 380 ms in beta.56. These are single cold visits. See the measurements for every first visit and warm return.

In separate editor checks, both builds opened the pinned note ten times. Each time the script clicked the native editor, typed a character and verified that Undo restored the original text.

| Pinned-note editing, median / p95 | Beta.56 | Beta.57 |
|---|---:|---:|
| Mouse release to editable Notes control | 950 / 1127 ms | 611 / 641 ms |
| Character sent to first readback from the editor | 126 / 148 ms | 119 / 148 ms |

In a separate check, 3 of 3 clicks and characters sent at the first observed full-width frame reached the beta.57 note. The input runner sent each pair 34–37 ms after the corresponding desktop presentation.

The Widgets dropdown also ran in six fresh private-session processes per build. With 1,000 notes, the median time for first keyboard focus was 2 ms on beta.56 and 2 ms on beta.57. Opening an untouched dropdown took 367 ms and 55 ms respectively. Each run exposed all 1,001 native choices including Off, displayed the original selection, retained a changed selection after leaving and reopening Widgets, and saved its ID in the encrypted profile.

The navigation target was met for 1 of two profile medians and 2 of two profile p95s.

All 80 native tests passed. Windows accessibility-provider checks verified current-tab names and button roles. A render test verified selected colors with a supplied Windows high-contrast palette. Test windows exercised 96, 144 and 192 DPI layouts. Rich-text tests verified that the editor changed low-contrast text for display and preserved its authored colors when saved. The VM results cover provider behavior and simulated DPI transitions. Audible Narrator, switching the signed-in desktop to high contrast and moving between physical mixed-DPI monitors were outside this setup.

The following samples came from the large-profile run. The first figure is private memory and the second is the full process working set, which includes shared Windows libraries. Each phase has one sample.

| Phase | Beta.56 | Beta.57 |
|---|---:|---:|
| Compact, pinned note visible | 7.25 / 27.77 MiB | 7.16 / 27.69 MiB |
| First opening of Notes | 6.21 / 26.57 MiB | 7.35 / 27.71 MiB |

The installer is 24.15 MB. The installed folder contains 45,625,002 bytes including its uninstaller, before user data or optional shared camera registration. An isolated installer upgrade from beta.56 verified 163 app payload files and the Buddy Start shortcut. Both installed versions reopened the same encrypted note in the Notes editor. The test installers used separate registration and shortcut locations. The isolated uninstall removed the executable, registration and shortcut. The regular VM installation remained in place. All ten packaged Buddy Camera files and all four OCR model and license files matched the published beta.56 portable ZIP byte for byte.

[Download Buddy beta.57](https://github.com/AaronCampbellit/Buddy-Work-Rust/releases/tag/v0.1.1-beta.57) · [Per-switch and per-cycle measurements](comparison/beta57-measurements.json) · [Watch the Windows walkthrough](https://github.com/AaronCampbellit/Buddy-Work-Rust/releases/download/v0.1.1-beta.57/Buddy-Walkthrough.mp4)
