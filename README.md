<img src="build/buddy-icon.png" align="right" width="84" alt="">

# Buddy

Buddy keeps notes, clipboard history, downloads, timers, and device controls in an island at the top of your desktop. Click the island or press **Ctrl+Alt+Space** to expand it. To open any of its 17 pages, right-click the island header or tray icon and choose **Workspaces**.

**[Download for Windows x64][setup]** · [Portable ZIP][portable] · [Release notes and checksums][release]

**0.1.1-beta.57** · 24.15 MB installer · about 45.63 MB installed on Windows 11 x64

[Beta.57 Windows test results](docs/beta57-verification.md) · [Watch the Windows walkthrough][walkthrough]

## What changed in beta.57

Buddy keeps the current page visible while it prepares the next one. On the Windows 11 test VM, returning to Clipboard with 25 images took 212 ms at the median, versus 679 ms in beta.56. The first visit to Widgets with 1,000 notes took 0.60 seconds, versus 2.87 seconds.

Opening a pinned note now reuses its preview during the animation. The editor shows the complete timestamp and adjusts hard-to-read pasted text for the active theme while preserving its saved colors. The GitHub updater and optional Buddy Camera are included.

## Workspaces

**Quick Access** keeps apps, websites, files, and folders on one shelf. **Clipboard** keeps a searchable history of text, links, and images. Open any screenshot at full size.

<p>
  <a href="https://raw.githubusercontent.com/AaronCampbellit/Buddy-Work-Rust/main/docs/screenshots/quick-shelf.png"><img src="docs/screenshots/quick-shelf.png" width="390" alt="Quick Access with a route brief, trail sign, reference folder, three websites and Notepad"></a>
  <a href="https://raw.githubusercontent.com/AaronCampbellit/Buddy-Work-Rust/main/docs/screenshots/clipboard-overflow.png"><img src="docs/screenshots/clipboard-overflow.png" width="390" alt="Clipboard in dark mode with an image, a map link and a scrollable grid of field notes"></a>
</p>

**Home** shows a selected note, including pasted images, alongside playback controls for the current track. The seek slider moves in 5-second steps, or 1-second steps for clips under 10 seconds, and can reach the exact end of a track. Drag the lower-right corner of an image in Home or Notes to resize it. Buddy keeps its proportions and remembers the size for that copy. Right-click the image for **Fit to note width**, **Show full size**, or **Show as preview**. **Notes** gives each title its own line in the list. Open a note to edit its formatted text, inline images, links, and reminder.

<p>
  <a href="https://raw.githubusercontent.com/AaronCampbellit/Buddy-Work-Rust/main/docs/screenshots/home-playing.png"><img src="docs/screenshots/home-playing.png" width="390" alt="Home with a coastal trail guide and the Harbor Loop track playing"></a>
  <a href="https://raw.githubusercontent.com/AaronCampbellit/Buddy-Work-Rust/main/docs/screenshots/rich-note.png"><img src="docs/screenshots/rich-note.png" width="390" alt="Notes showing the editable Coastal trail guide with an inline map palette and link"></a>
</p>

The **Workspaces** menu follows Buddy’s appearance. Use the arrow keys to browse pages, **Enter** to open one, or **Escape** to return to the control you were using.

<p>
  <a href="https://raw.githubusercontent.com/AaronCampbellit/Buddy-Work-Rust/main/docs/screenshots/workspaces-menu.png"><img src="docs/screenshots/workspaces-menu.png" width="680" alt="Buddy in dark mode with its rounded right-click menu and the Workspaces submenu open"></a>
</p>

## Features

| Workspace | What you can do |
| --- | --- |
| **[Notes and reminders](#notes-and-side-widgets)** | Search notes by title or body, paste formatted text and inline images, open web links, and schedule or snooze reminders. Edit a note directly in its side widget. |
| **[Clipboard and images](#image-markup-ocr-and-rewrite)** | Find and pin copied text, links, and images. Crop or annotate an image, export a PNG, or extract Latin-script text with local OCR. |
| **[Focus and timers](#notes-and-side-widgets)** | Run Pomodoro focus sessions with short and long breaks. Record stopwatch laps and keep either timer beside the island. |
| **[Quick Access and files](#file-shelf-and-downloads)** | Pin websites and apps, drag files or folders onto the shelf, and choose whether to link the original or keep a separate copy. Find recent downloads and reveal them in Explorer. |
| **[Media and notifications](#media-and-notifications)** | Control playback in compatible apps. With Windows notification access enabled, choose whether previews show an icon, a title, or the full message. |
| **[Audio and camera](#audio-and-camera)** | Mute or change volume, choose default audio devices, and adjust supported camera controls. The virtual camera studio adds backgrounds, picture-in-picture, and a standby screen. |
| **[Island settings](#settings-and-diagnostics)** | Choose a monitor, screen position, theme, and scale. Open on click or hover, reduce motion, or hide the island during fullscreen apps. |
| **[Rewrite](#image-markup-ocr-and-rewrite) and [diagnostics](#settings-and-diagnostics)** | Send selected text to a separately installed Codex CLI for an optional rewrite. Capture a local performance report or check GitHub for a newer Buddy release. |

## File shelf and Downloads

Filter the shelf to **Files** to see linked originals and saved copies. **Downloads** shows recent files with their sizes and actions to open them or reveal them in Explorer.

<p>
  <a href="https://raw.githubusercontent.com/AaronCampbellit/Buddy-Work-Rust/main/docs/screenshots/file-shelf.png"><img src="docs/screenshots/file-shelf.png" width="390" alt="The Files filter on the shelf, showing a linked route brief and a saved copy of a trail sign"></a>
  <a href="https://raw.githubusercontent.com/AaronCampbellit/Buddy-Work-Rust/main/docs/screenshots/downloads.png"><img src="docs/screenshots/downloads.png" width="390" alt="Downloads history for the trail sign and route brief, with actions on each file"></a>
</p>

## Image markup, OCR and Rewrite

Open a clipboard image in **Image markup**. Use the editor to crop, annotate, or export it. Here a blue rectangle marks the meeting details on a trail sign.

<p>
  <a href="https://raw.githubusercontent.com/AaronCampbellit/Buddy-Work-Rust/main/docs/screenshots/markup-library.png"><img src="docs/screenshots/markup-library.png" width="390" alt="Image markup with the clipboard image selected and controls to choose an image, open the editor or save a PNG"></a>
  <a href="https://raw.githubusercontent.com/AaronCampbellit/Buddy-Work-Rust/main/docs/screenshots/markup-annotated.png"><img src="docs/screenshots/markup-annotated.png" width="390" alt="Image editor with the rectangle tool selected and the meeting details outlined in blue"></a>
</p>

**Read image text** recognizes words locally and lets you copy the result. **AI Rewrite** lets you choose a tone and review the source before sending it through your separately installed Codex CLI.

<p>
  <a href="https://raw.githubusercontent.com/AaronCampbellit/Buddy-Work-Rust/main/docs/screenshots/ocr.png"><img src="docs/screenshots/ocr.png" width="390" alt="Local OCR showing the detected words and the full text from the Harbor Loop trail sign"></a>
  <a href="https://raw.githubusercontent.com/AaronCampbellit/Buddy-Work-Rust/main/docs/screenshots/rewrite.png"><img src="docs/screenshots/rewrite.png" width="390" alt="AI Rewrite showing a draft request to review trail signs, the Clearer tone, and an empty result pane"></a>
</p>

## Notes and side widgets

**Widgets** holds the Pomodoro timer, stopwatch, laps, and side-widget pickers. A pinned note stays editable beside the compact island. A pinned clipboard image keeps its preview and actions within reach.

<p>
  <a href="https://raw.githubusercontent.com/AaronCampbellit/Buddy-Work-Rust/main/docs/screenshots/widgets-current.png"><img src="docs/screenshots/widgets-current.png" width="840" alt="Widgets showing a focus countdown, completed sessions, a stopwatch and lap times"></a>
</p>

### Pin a note

1. Open **Notes** and choose **New note**. Type a title and body. Buddy saves your edits automatically.
2. Open **Widgets** in the island header. Under **Side widgets**, choose your note, then collapse the island.
3. Edit the title or body directly in the widget. Press **Ctrl+V** or right-click and choose **Paste** to insert an image at the cursor. The widget saves as you edit. Choose **Open note in Buddy** to continue in the main editor.

<p>
  <a href="https://raw.githubusercontent.com/AaronCampbellit/Buddy-Work-Rust/main/docs/screenshots/rich-pinned-note.png"><img src="docs/screenshots/rich-pinned-note.png" width="390" alt="Editable pinned note in dark mode with readable body text, a colored inline image, a map link, and a reminder field"></a>
  <a href="https://raw.githubusercontent.com/AaronCampbellit/Buddy-Work-Rust/main/docs/screenshots/pinned-clipboard.png"><img src="docs/screenshots/pinned-clipboard.png" width="390" alt="Pinned clipboard widget showing the map palette and clipboard actions"></a>
</p>

## Media and notifications

**Media** shows the current Windows media session with playback and seek controls. The **notification center** collects recent notifications when Windows access is enabled. The capture shows the empty inbox.

<p>
  <a href="https://raw.githubusercontent.com/AaronCampbellit/Buddy-Work-Rust/main/docs/screenshots/media-playing.png"><img src="docs/screenshots/media-playing.png" width="390" alt="Media showing Harbor Loop by Field Recordings with playback position and transport controls"></a>
  <a href="https://raw.githubusercontent.com/AaronCampbellit/Buddy-Work-Rust/main/docs/screenshots/recent-notifications.png"><img src="docs/screenshots/recent-notifications.png" width="390" alt="Recent notifications page with an empty inbox"></a>
</p>

## Audio and camera

Switch between **Input** and **Output** to manage microphones and playback devices. The Windows test VM had no connected audio endpoints.

<p>
  <a href="https://raw.githubusercontent.com/AaronCampbellit/Buddy-Work-Rust/main/docs/screenshots/devices.png"><img src="docs/screenshots/devices.png" width="390" alt="Devices with the Input tab selected and no connected microphones"></a>
  <a href="https://raw.githubusercontent.com/AaronCampbellit/Buddy-Work-Rust/main/docs/screenshots/audio-output.png"><img src="docs/screenshots/audio-output.png" width="390" alt="Devices with the Output tab selected and no connected playback devices"></a>
</p>

In **Virtual camera**, choose **Start virtual camera** to use your selected input. On a first start, Buddy uses the only connected camera or asks which one to use. If Windows needs the shared Buddy Camera component, Start offers its one-time installation. Once the output is running, choose **Buddy Camera (Windows Virtual Camera)** in your calling app.

The physical **Camera** page separates framing from picture adjustments. These screenshots show both control panels with the preview off.

<p>
  <a href="https://raw.githubusercontent.com/AaronCampbellit/Buddy-Work-Rust/main/docs/screenshots/camera.png"><img src="docs/screenshots/camera.png" width="390" alt="Camera Framing tab with preview selection and pan, tilt and zoom controls"></a>
  <a href="https://raw.githubusercontent.com/AaronCampbellit/Buddy-Work-Rust/main/docs/screenshots/camera-picture.png"><img src="docs/screenshots/camera-picture.png" width="390" alt="Camera Picture tab for a connected camera’s image adjustments"></a>
</p>

### Virtual camera studio

Choose a **Background**, add a **Name & logo**, or configure **Picture-in-picture**. The **Standby**, **Saved scenes**, and **Camera & output** tabs handle what viewers see between calls and which source supplies the video.

<p>
  <a href="https://raw.githubusercontent.com/AaronCampbellit/Buddy-Work-Rust/main/docs/screenshots/studio.png"><img src="docs/screenshots/studio.png" width="390" alt="Virtual camera Background tab with background options and Add image"></a>
  <a href="https://raw.githubusercontent.com/AaronCampbellit/Buddy-Work-Rust/main/docs/screenshots/studio-name.png"><img src="docs/screenshots/studio-name.png" width="390" alt="Name and logo tab with the logo corner setting and an option to add an image"></a>
  <a href="https://raw.githubusercontent.com/AaronCampbellit/Buddy-Work-Rust/main/docs/screenshots/studio-pip.png"><img src="docs/screenshots/studio-pip.png" width="390" alt="Picture-in-picture tab with the inset corner setting"></a>
  <a href="https://raw.githubusercontent.com/AaronCampbellit/Buddy-Work-Rust/main/docs/screenshots/studio-standby.png"><img src="docs/screenshots/studio-standby.png" width="390" alt="Standby tab with color and image controls"></a>
  <a href="https://raw.githubusercontent.com/AaronCampbellit/Buddy-Work-Rust/main/docs/screenshots/studio-scenes.png"><img src="docs/screenshots/studio-scenes.png" width="390" alt="Saved scenes tab with its scene selector"></a>
  <a href="https://raw.githubusercontent.com/AaronCampbellit/Buddy-Work-Rust/main/docs/screenshots/studio-output.png"><img src="docs/screenshots/studio-output.png" width="390" alt="Camera and output tab with camera and input format selectors"></a>
</p>

## Settings and diagnostics

**General** includes launch at login, performance capture, and update checks. **Appearance** lets you set custom colors, order the tabs, and adjust motion and scale. Island scale runs from 75% to 175% in 5-percentage-point steps.

<p>
  <a href="https://raw.githubusercontent.com/AaronCampbellit/Buddy-Work-Rust/main/docs/screenshots/settings.png"><img src="docs/screenshots/settings.png" width="390" alt="General settings with launch-at-login and performance diagnostics"></a>
  <a href="https://raw.githubusercontent.com/AaronCampbellit/Buddy-Work-Rust/main/docs/screenshots/appearance.png"><img src="docs/screenshots/appearance.png" width="390" alt="Appearance settings with custom color swatches for the accent, background, fields and text"></a>
</p>

**Island** sets the monitor, opening mode, and placement. **Notifications** controls preview privacy, grouping, and duration.

<p>
  <a href="https://raw.githubusercontent.com/AaronCampbellit/Buddy-Work-Rust/main/docs/screenshots/settings-island.png"><img src="docs/screenshots/settings-island.png" width="390" alt="Island settings with display, top-left placement and click-to-open mode"></a>
  <a href="https://raw.githubusercontent.com/AaronCampbellit/Buddy-Work-Rust/main/docs/screenshots/settings-notifications.png"><img src="docs/screenshots/settings-notifications.png" width="390" alt="Notification preferences with preview, privacy, grouping and duration controls"></a>
</p>

**AI Rewrite** manages CLI sign-in and rewrite preferences. **Saved files** opens the shelf or changes where Buddy stores its copies.

<p>
  <a href="https://raw.githubusercontent.com/AaronCampbellit/Buddy-Work-Rust/main/docs/screenshots/settings-rewrite.png"><img src="docs/screenshots/settings-rewrite.png" width="390" alt="AI Rewrite settings with CLI sign-in and connection status"></a>
  <a href="https://raw.githubusercontent.com/AaronCampbellit/Buddy-Work-Rust/main/docs/screenshots/settings-files.png"><img src="docs/screenshots/settings-files.png" width="390" alt="Saved files settings with shortcuts for the storage folder and file shelf"></a>
</p>

**Updates and diagnostics** can record 15 seconds of local CPU, memory, and handle counts, open the report folder, or check GitHub for a newer Buddy release.

<p>
  <a href="https://raw.githubusercontent.com/AaronCampbellit/Buddy-Work-Rust/main/docs/screenshots/diagnostics.png"><img src="docs/screenshots/diagnostics.png" width="390" alt="Updates and diagnostics with buttons to capture a report, open reports, check for updates and open a release"></a>
</p>

## Island motion

<details>
<summary><strong>Watch the island open and close</strong></summary>

When you switch tabs, Buddy presents the next page and its toolbar together. Returning to Notes preserves the list and its scroll position when the notes and search are unchanged. You can also select a tab while the island is opening. Buddy opens the last tab you select when the island reaches full width. Closing the island cancels that selection. Either Windows’ animation setting or Buddy’s **Reduce motion** switch can make the transition immediate.

**Opening a pinned note.** The tabs, note text, and inline image fade in as the island expands. You can edit the note directly once it opens. The beta.57 Windows 11 recording shows startup, opening a pinned note, and switching between Notes, Clipboard, Quick Access, Home, and Widgets. [Watch the walkthrough][walkthrough]

<picture>
  <source media="(prefers-reduced-motion: reduce)" srcset="docs/screenshots/notes.png">
  <img src="docs/screenshots/island-motion.png" alt="The pinned Coastal trail guide opens into the main Notes editor with its inline image and map link">
</picture>

**Clicking during a close.** This beta.49 recording shows the island reversing direction when clicked partway through closing.

<picture>
  <source media="(prefers-reduced-motion: reduce)" srcset="docs/screenshots/home-playing.png">
  <img src="docs/screenshots/island-reversal.png" alt="The island starts closing, then reverses at the click and returns to the full Home workspace">
</picture>

</details>

[Compare the web and native interfaces side by side](docs/ui-comparison.md) for twelve matched views on Windows 11 and the startup and memory measurements.

## Install and permissions

Windows lists the app as **Buddy** in Start and Installed apps. If another edition already owns the Buddy Start shortcut, this edition adds **Buddy** in the **Buddy-Work-Rust** Start menu folder.

The installer runs under your Windows user account and is unsigned. The app folder uses about 45.63 MB, including 24.54 MB of camera files and 12.23 MB for local OCR. The optional shared Buddy Camera component uses about 27 MB more when registered. These sizes exclude user data. The release also includes an unsigned MSIX for organizations that sign and deploy their own packages. [All downloads and SHA-256 checksums][release]

Windows encrypts saved notes and clipboard history for the current user. OCR runs on your device. Reading other apps’ notifications requires Windows consent, and registering the optional virtual camera can require administrator approval. [Feature permissions](native-rust/README.md#features-and-access)

## Build from source

Buddy uses Rust and native Win32 controls. Build from `native-rust` on Windows x64. To package the app, extract the matching portable ZIP and pass its `Buddy\camera` folder to the packager. [Build and packaging instructions](native-rust/README.md#build-and-package-on-windows-x64)

[setup]: https://github.com/AaronCampbellit/Buddy-Work-Rust/releases/download/v0.1.1-beta.57/Buddy-Setup-x64.exe
[portable]: https://github.com/AaronCampbellit/Buddy-Work-Rust/releases/download/v0.1.1-beta.57/Buddy-Portable-x64.zip
[walkthrough]: https://github.com/AaronCampbellit/Buddy-Work-Rust/releases/download/v0.1.1-beta.57/Buddy-Walkthrough.mp4
[release]: https://github.com/AaronCampbellit/Buddy-Work-Rust/releases/tag/v0.1.1-beta.57
