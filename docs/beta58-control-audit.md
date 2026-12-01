# Buddy beta.58 Windows control audit

## The report capture

In beta.57, a 15-second capture produced a valid CSV, but the Diagnostics workspace displayed an empty, editable Report field. It also offered Open release before it knew whether an update existed.

Beta.58 displays the latest capture on the page. In the signed-in Windows 11 test, the tester started a capture, changed workspaces, returned after it finished, and compared the filename and counters on screen with the saved CSV. The CSV contained 15 samples and five columns. Starting a second capture was disabled while the first ran. The reports button opened Explorer at the directory containing that exact CSV. Buddy writes each capture to a temporary file and publishes the CSV after closing it, so that opening a just-finished capture cannot race the writer.

![Buddy showing a completed capture in Updates and diagnostics](screenshots/diagnostics.png)

## Control coverage

The signed-in desktop pass used a separate encrypted profile, opened all 17 workspaces and visited all six Settings categories. A second recording visits each workspace and Settings category with Windows client animations enabled, then restores the previous motion setting. [Watch the full workspace walkthrough](https://github.com/AaronCampbellit/Buddy-Work-Rust/releases/download/v0.1.1-beta.58/Buddy-Workspaces.mp4)

Additional checks operated the app’s Win32 controls on private Windows stations. Those checks could use known notes, files, clipboard contents, device lists and player states without changing the user’s desktop.

| Area | What was checked |
| --- | --- |
| Home, Notes and side widgets | Select a Home note, open the editor, search, edit, save, pin and unpin. Exercise note actions, reminder menus, delete and undo. The Notes search hint and menu button have rendered regression checks. The pinned-widget image-size menu was exercised with Full size, Fit to note width, and Preview. Each saved selection was checked by reopening the encrypted profile and comparing both pastes of the same image. |
| Clipboard, Quick Access, File shelf and Downloads | Change search and filter options, add app and website pins, enter file paths, use file actions and remove download entries. The Clipboard Save As action wrote a PNG with the same dimensions and sampled pixels as the source. |
| Timers and widgets | Exercise the Pomodoro and stopwatch controls and widget pickers against known timer states. |
| Audio | Use the Input and Output tabs, refresh, choose a device, toggle mute, set volume and default routes, and open the nested per-app mixer commands. Fixture endpoints record the requested route and volume. |
| Camera and Virtual camera studio | Visit Framing and Picture with an empty Windows camera inventory. Visit all six Studio sections, open effect menus, settings and image choosers, and check the feedback when no camera is selected. |
| Image markup and Read image text | Paste an image into Markup, verify selection and the enabled Save PNG, Open editor, and Read text actions, and export the selected clipboard image through the Markup Save As dialog. The exported PNG matched the original image pixel for pixel. Run local OCR against a known image, leave and revisit the page, rescan after replacing the clipboard, select a word and compare the copied text. |
| Media and Notifications | Check the player’s session-dependent controls, open the recent-notifications popup, and exercise the private notification history. |
| AI Rewrite | Select all four tones, edit the input, check empty-result behavior, open Rewrite settings, and return. The private tests use a CLI fixture for account-dependent paths. |
| Settings and diagnostics | Check General, Appearance, Island, Notifications, AI Rewrite, and Saved files. Exercise the diagnostic capture, report preview, folder action, and update check. |

Thirteen workspace action suites passed 494 checks, including 150 native button activations, 73 popup-menu choices and two mouse clicks on Notes rows across Home, Notes, Clipboard, file workspaces, timers, and collapsed cards. They confirmed application launch with a disposable executable, saved file and folder copies, and checked that removing shelf entries preserved the originals. Follow-up tests opened image previews from both the shelf and Downloads, and exported an image directly from the collapsed Clipboard card. The Recycle Bin test declined the first confirmation and accepted the second. The copy’s Windows file ID resolved to the Recycle Bin after removal. Its shelf entry was gone and the original file and its linked entry remained. Device checks included 31 distinct Studio menu options. Image markup checks exercised all ten tools, six colors, undo, redo, and copying the edited image. Both export options wrote PNGs through the Windows Save As dialog. The original matched every source pixel, and the annotation changed 2,490 pixels in the 800 × 240 image.

The signed-in shell checks opened the notifications popup and dismissed it with Escape, navigated from the island menu, resized the island with the mouse, waited for temporary hide to expire, paused and resumed services, and quit the isolated instance. Resume used the Windows tray callback to open the menu. Its command was selected with the mouse.

## What the Settings checks exercised

The Windows Settings pass covered 60 entries across the six categories. It recorded 83 native button activations, 20 menu selections and 49 assertions against the encrypted settings file. Counts include repeated interactions such as toggling a setting on and off. The startup check redirected the test process’s Windows registry to a disposable key and verified that the Run entry pointed to the right executable and was removed on request. The file relocation check moved real temporary files. Reset was tested with both No and Yes. A pixel check also confirmed the active accent swatch was present in the transition frame. [Settings control-by-control results](beta58-settings-controls.csv)

![Appearance transition frame showing the accent, background, and field swatches](screenshots/appearance-transition.png)

## Where real equipment or an account matters

The signed-in VM had no physical webcam. Live camera frames, third-party video calls, audio reaching a physical output, a real account sign-in, and a hosted rewrite need an equipped machine or account. The camera tests also used simulated hardware to exercise property changes, format selection and Studio scenes. The model, sign-in, cancellation and error paths used a local test CLI. The tests verified the browser handoff and a lookup using a loopback UNC path. They did not launch a real browser for a third-party website or delete a file from a remote network share.

## Release and upgrade checks

The final Windows test suite passed all 84 tests, including 36 private-station and other opt-in tests run individually. The signed-in walkthrough used the packaged executable’s SHA-256. The recording shows a capture starting, other workspaces and Settings opening, and the completed report after returning. It runs for 18.33 seconds. [Watch the recording](https://github.com/AaronCampbellit/Buddy-Work-Rust/releases/download/v0.1.1-beta.58/Buddy-Walkthrough.mp4)

The portable ZIP and MSIX contained identical application payloads. The per-user installer upgrade was exercised with separate installation and registry paths on Windows 11. Buddy reopened an encrypted test note after upgrading from beta.57, and uninstall removed the test executable, shortcut, and registration. The installed folder contained 45,660,840 bytes, including its uninstaller. This excludes user data and the optional machine-wide camera installation.
