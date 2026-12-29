<img src="build/buddy-icon.png" align="right" width="84" alt="">

# Buddy

Buddy keeps notes, clipboard history, downloads, timers, and device controls in an island at the top of your desktop, or in a small pill inside the Windows 11 taskbar. Click the island or press **Ctrl+Alt+Space** to expand it. Right-click the tray icon and choose **Workspaces** to open a page.

**[Download Buddy 0.1.1-beta.68 for Windows 11 x64][setup]** · [Portable ZIP][portable] · [Unsigned MSIX][msix] · [SHA-256 checksums][checksums] · [Prerelease notes][release]

Already running an earlier beta? Choose **Settings → General → Check now** to find beta.68. Quit Buddy before upgrading. Run the installer or extract the entire portable ZIP to a new folder and run `Buddy\Buddy.exe`. Both use your existing Buddy Work profile.

## Changes in beta.68

- **Taskbar pill** — Buddy can sit inside the Windows 11 taskbar. Choose **Settings → Island → Placement → taskbar**. Hover over or click the pill to open Buddy from the taskbar, using the same opening mode as before. The top of the screen remains the default.
- **When the taskbar is full** — The pill sits beside the notification area and moves to the left side if it doesn’t fit there. If neither side has room, only the tray icon stays. Click it to open Buddy from the taskbar corner. The pill returns when space frees up.
- **Side widgets** — With the taskbar pill, widgets stand on the taskbar at the right side of the screen. In every placement, they no longer jump or flicker while a timer runs, and paging through them no longer leaves pieces behind.

## Changes in beta.67

- **Virtual camera** — Buddy now uses a Rust host and Windows camera source. Background blur and replacement run faster with the same local AI model. If you already use Buddy Camera, close camera clients, stop the output and choose **Install camera component** in the camera studio to upgrade the shared Windows component. Windows requests administrator approval.
- **Calendar** — Buddy now reads your calendar through a Rust worker without launching PowerShell. Open Classic Outlook, sign in, and enable **Settings → General → Classic Outlook calendar**.

[Windows control audit](docs/beta58-control-audit.md) · [Watch all 17 workspaces][pages-video] · [Watch a diagnostics capture][walkthrough] · [Beta.57 performance measurements](docs/beta57-verification.md)

## Changes in beta.66

- **Quick Access** can save and restore website links. In **Settings → Saved files**, save a dated copy or turn on automatic backup. The JSON files contain names and full URLs in plain text, so choose a private folder.
- **Clipboard** opens text and links in a local editor. With the Codex CLI installed, choose your default editor in **Settings → AI Rewrite**.
- **Updates** are checked daily at 9 AM and 1 PM local time. A red dot on Settings means an update is available.
- **Calendar** now resizes the island and its rounded edges together when switching to Year view.

## Agent Mode blackout in beta.65

Right-click the island header or Buddy’s tray icon and choose **Agent Mode blackout**. Buddy hides the pointer. Double-click the left mouse button or press **Ctrl+Alt+B** to return.

Buddy consumes physical left clicks while the cover is up so waking the screens won’t click an unseen control. Mouse events marked by Windows as injected pass through to the desktop. Agents that use a hardware mouse or a virtual device that appears physical may still wake the screens.

Typing, right-clicks, and scrolling can still interact with the desktop. Use **Win+L** when you need to secure your computer.

Buddy asks Windows to exclude the black cover from compatible screenshot tools. Test your agent’s screenshot method before leaving it unattended. Screen sharing and recordings that honor this setting can still show your desktop to others.

While Agent Mode is on, Buddy asks Windows to keep the computer and displays awake. This can increase battery use. Leaving Agent Mode, locking Windows, disconnecting the session, or quitting Buddy releases the request. Your power plan, lid-close behavior, and automatic lock policies stay in effect.

## Changes in beta.63

- **Home** now has optional cards for your calendar, shortcuts, reminders, pinned clipboard items, timers, and clock. You can scroll a note without clicking first. The preview uses the same dark-theme text colors as Notes.
- **Quick Access** has separate app and link editors with previews. Drag cards to reorder them, or move a focused card with **Ctrl+Left** or **Ctrl+Right**.
- **Calendar** accepts independent fiscal start and end dates, including the year. Week numbers appear in all three views. The current week opens on today, with earlier days available above it.

### Calendar and screenshot options

Choose **Settings → General → Default calendar view** to open Calendar in **Week**, **Month**, or **Year**. Month is the initial setting. Changing views inside Calendar leaves that preference alone. Week uses thin lines between days to keep each day's meetings together.

After an image copy, Buddy checks for a banner covering the island and briefly brings the island forward if needed. You can keep typing in the active app. **Ctrl+Alt+Space** also opens Buddy if a Windows overlay blocks the pointer.

## Customize Home

Go to **Settings → General → Customize Home**. Turn sections on or off and use the arrows to reorder them. Put Notes on the left or right, hide it for a two-column dashboard, or turn off all the sections to give Notes the full width.

Select **Choose items** to pick individual Quick Access shortcuts and pinned clipboard items. Checking an item turns its section on. Use **Back to layout** to continue arranging cards. **Save** applies the layout and selections together. **Cancel** discards the changes.

- Hover over a note to scroll it without clicking. The cards scroll separately.
- **Quick Access** shows the items you choose in shelf order. Click one to launch the app, website, file, or folder.
- **Pinned clipboard** only shows items you’ve pinned in Clipboard and selected for Home. Click an item to copy it, including links and images.
- **Today’s calendar** lists the day’s events from Classic Outlook, including past and all-day events. Click an event to read the details in Calendar.
- **Reminders** opens the selected note. **Clock** shows local time, date, and week number.
- **Timers** shows the current focus or break countdown and stopwatch. Select it for timer controls.

## Calendar

Open Classic Outlook and sign in, then turn on **Settings → General → Classic Outlook calendar**. Calendar starts off. Buddy reads your default calendar locally. Returning to the tab reuses the last five minutes of calendar data in memory. Choose **Refresh** for changes, or switch Calendar off to clear the data.

- **Week** opens with today at the top. Scroll up for earlier days or choose **Today** to return. Other weeks start on Monday. Each day shows its events, including events that span several days. A line through a meeting means it has ended today.
- **Month** marks days with events. Select a date to see its agenda on the right.
- **Year** shows the dates of all twelve months. Click a date to open that day's agenda in Month. The year grid works without loading a year of Outlook appointments.

Use the arrows to change periods or **Today** to return to the current date. Select an event to read its details on the right. **Open link** lists meeting links. Choose **Back** to return to the agenda.

### Fiscal dates and week numbers

In **Settings → General**, set **Fiscal year start** and **Fiscal year end** separately. Both dates include the year and both are part of the range. To turn off fiscal numbering, uncheck either date in its picker. If an earlier version saved only the month and day, enter the full dates to enable fiscal weeks.

Week 1 begins on the first included date. Each Monday starts the next week. For example, October 26, 2026 through October 31, 2027 gives FY 2027 a total of 53 weeks. December 23 falls in Week 9, and January 1 falls in Week 10.

**Week** shows the number above the agenda. **Month** and **Year** show a **WK** column. With fiscal dates set, rows outside the range have no fiscal number. Without fiscal dates, Buddy shows ISO week numbers.

For a range of 52 or 53 full Monday–Sunday weeks, **Year** groups the periods into four columns, one per quarter. The periods follow a 4–4–5 week pattern, with an extra week in the first period of a 53-week year. Choose **Calendar year** to switch back to regular months.

## What changed in beta.60

Buddy uses a blue folded B with a pill-shaped island in the notification area and Start menu. The installer refreshes the Start shortcut on upgrade. Windows can place the tray icon under the hidden icons arrow.

## What changed in beta.59

Buddy retries tray registration at sign-in and after Explorer restarts. You can scroll anywhere over a Home note card and right-click clipboard text or a link to edit a draft.

Right-click the island header for quick settings. Choose a duration below **Hide Buddy**, then click **Hide Buddy** to start it. **Remember** sets a separate timer for returning to your workspace. Reopen within 15 seconds by default to resume your note or image. Choose **Off** to start at Home every time. **More** opens the full command menu.

In **Notes**, type a word or phrase to filter titles and bodies. Use the arrows under Search, **Enter**, or **Shift+Enter** to visit matches in sidebar order. The counter includes every matching note. Highlights stay visible when you select another result and disappear when you clear Search.

Beta.59 introduced the optional Classic Outlook calendar with a seven-day agenda.

In **Settings → Island**, set **Minimized width** to **Auto** to fit the caption or enter a width from 50 to 840. Set **Minimized height** from 24 to 160 (default 40). These dimensions follow display scaling and leave the expanded view unchanged. A fixed width can shorten long captions. By default the compact island shows the date and time. Starting a focus timer or the stopwatch adds its readout alongside the clock, and both can appear together. Stopping them shrinks the island again. Moving the pointer away collapses an unpinned island even when a text field has focus. Open the island to reach the notification bell.

Home shows the selected note’s name once, in the dropdown. In Notes, the narrower selector leaves more room to edit, and the reminder date and remove button sit beside the title. Clipboard now has a **Pinned** filter that works with search. Virtual camera previews appear directly in the studio.

Image markup opens inside the island. Use **Text**, click the image, type, and press **Enter** to place the label. **Shift+Enter** adds a line. Drag the placed label to move it or drag a corner to resize it. Shapes preview as you drag, the crop tool dims the area you’ll remove, and selected annotations have resize handles. Clipboard history and the pinned clipboard widget both preview and copy the edited image. Copying your edits keeps them in the same history entry. In the editor, **Save** exports the crop and annotations as a PNG. Choose **Save original** in tool history to export the source image. [Compare the original and Rust editors drawing the same rectangle.](docs/screenshots/clipboard-editor-comparison.png)

## What changed in beta.58

**Updates and diagnostics** now shows what Buddy captured. Start a 15-second recording, use another page, and come back to see the CSV filename, memory use, CPU time, and handle count. **Open reports folder** takes you to the saved CSV. The update checker shows when a download is available.

The **Media** page now shows the current track and the controls the player supports. **Read image text** remembers the image when you leave the page, so you can return and rescan it. Notes has a clearer search hint and a visible menu for note actions. Image sizing commands also work in the pinned-note widget. Settings now keeps capture feedback visible and uses Buddy’s colors and scale for its own dialogs. The Appearance swatches and slider stay visible as the island animates.

## Workspaces

<details>
<summary><strong>See all 17 workspaces on the beta.58 Windows test VM</strong></summary>

Read left to right. The rows show Home, Notes, and Quick Access • File shelf, Clipboard, and Image markup • Read image text, Downloads, and Timers • Media, Notifications, and Audio • Camera, Virtual camera studio, and AI Rewrite • Settings and Diagnostics. Device pages show the VM’s available devices.

[![All 17 Buddy workspaces captured on Windows 11, arranged three per row](docs/screenshots/beta58-workspaces.png)](docs/screenshots/beta58-workspaces.png)

</details>

**Quick Access** keeps apps, websites, files, and folders on one shelf. **Clipboard** keeps a searchable history of text, links, and images. Open any screenshot at full size.

<p>
  <a href="https://raw.githubusercontent.com/AaronCampbellit/Buddy-Work-Rust/main/docs/screenshots/quick-shelf.png"><img src="docs/screenshots/quick-shelf.png" width="390" alt="Quick Access showing linked files and website pins"></a>
  <a href="https://raw.githubusercontent.com/AaronCampbellit/Buddy-Work-Rust/main/docs/screenshots/clipboard-overflow.png"><img src="docs/screenshots/clipboard-overflow.png" width="390" alt="Clipboard in dark mode showing image, text, and link cards with their actions"></a>
</p>

**Home** shows a selected note, including pasted images, alongside playback controls for the current track. The seek slider moves in 5-second steps, or 1-second steps for clips under 10 seconds, and can reach the exact end of a track. Drag the lower-right corner of an image in Home or Notes to resize it. Buddy keeps its proportions and remembers the size for that copy. Right-click the image for **Fit to note width**, **Show full size**, or **Show as preview**. **Notes** gives each title its own line in the list. Open a note to edit its formatted text, inline images, links, and reminder.

<p>
  <a href="https://raw.githubusercontent.com/AaronCampbellit/Buddy-Work-Rust/main/docs/screenshots/home-playing.png"><img src="docs/screenshots/home-playing.png" width="390" alt="Home with a coastal trail guide and the Harbor Loop track playing"></a>
  <a href="https://raw.githubusercontent.com/AaronCampbellit/Buddy-Work-Rust/main/docs/screenshots/rich-note.png"><img src="docs/screenshots/rich-note.png" width="390" alt="Notes showing the Coastal trail guide, its inline color palette and a clickable map link"></a>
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

In **Quick Access**, choose **+ App** to browse for a Windows application, drop an .exe into the editor, or paste its path. Choose **+ Link** to type or paste a website address. Buddy suggests a name and adds HTTPS to bare domains. Check the preview, give it a custom name if you like, then choose **Pin app** or **Pin link**.

Drag any card onto another to change its position. You can also focus a card and press **Ctrl+Left** or **Ctrl+Right**, or open **…** for move options. When you filter or search the shelf, moving a card leaves hidden items in place. Use **… → Edit shortcut** to rename an app or link or change its destination.

To back up your websites, go to **Settings → Saved files → Quick Access links**. You can also right-click an empty area of the shelf and choose **Quick Access link backups…**.

- **Save a copy** creates a dated JSON file with your website names and full URLs in shelf order. Later edits leave that copy intact.
- **Automatic backup → Turn on** creates a separate file and updates it as you add, edit, move or remove links. Turning it off keeps the last file.
- **Restore links…** lets you pick a backup from any folder, including after reinstalling Buddy. Buddy adds missing websites and keeps your existing pins and names. If the 16-shortcut limit would be exceeded, make space and try again.

These files contain plain text. Choose a private, backed-up location with **Change folder** to protect against losing your device. Use **Open folder** to find the copies. App shortcuts and files stay separate.

Filter the shelf to **Files** to see linked originals and saved copies. **Downloads** shows recent files with their sizes and actions to open them or reveal them in Explorer. Choosing **Delete saved copy** moves the Buddy-managed copy to the Windows Recycle Bin.

<p>
  <a href="https://raw.githubusercontent.com/AaronCampbellit/Buddy-Work-Rust/main/docs/screenshots/file-shelf.png"><img src="docs/screenshots/file-shelf.png" width="390" alt="The Files filter on the shelf, showing a linked route brief and a saved copy of a trail sign"></a>
  <a href="https://raw.githubusercontent.com/AaronCampbellit/Buddy-Work-Rust/main/docs/screenshots/downloads.png"><img src="docs/screenshots/downloads.png" width="390" alt="Downloads history for the trail sign and route brief, with actions on each file"></a>
</p>

## Image markup, OCR and Rewrite

Open a clipboard image in **Image markup**. Hover over a tool or color swatch to see its name. Use the editor to crop, annotate, or export the image. Here a blue rectangle marks the meeting details on a trail sign.

<p>
  <a href="https://raw.githubusercontent.com/AaronCampbellit/Buddy-Work-Rust/main/docs/screenshots/markup-library.png"><img src="docs/screenshots/markup-library.png" width="390" alt="Image markup with the clipboard image selected and controls to choose an image, open the editor or save a PNG"></a>
  <a href="https://raw.githubusercontent.com/AaronCampbellit/Buddy-Work-Rust/main/docs/screenshots/markup-annotated.png"><img src="docs/screenshots/markup-annotated.png" width="390" alt="Image editor with the rectangle tool selected and the meeting details outlined in blue"></a>
</p>

Right-click a text or link card in **Clipboard**, or select its pencil. **Text editor** opens a local draft. Choose **Copy text** to put your edits on the clipboard or **Save as new** to keep a separate item in history. Your original stays intact. Clicking the card itself still copies text or opens a link.

With the Codex CLI installed, choose **Settings → AI Rewrite → Default clipboard editor** to open either **Text editor** or **AI Rewrite** from the pencil and right-click actions. Buddy falls back to Text editor whenever it cannot find the CLI. Opening a draft never sends it for rewriting.

**Read image text** recognizes words locally and lets you copy the result. **AI Rewrite** lets you choose a tone and review the source before sending it through your separately installed Codex CLI.

<p>
  <a href="https://raw.githubusercontent.com/AaronCampbellit/Buddy-Work-Rust/main/docs/screenshots/ocr.png"><img src="docs/screenshots/ocr.png" width="390" alt="Local OCR showing the detected words and the full text from the Harbor Loop trail sign"></a>
  <a href="https://raw.githubusercontent.com/AaronCampbellit/Buddy-Work-Rust/main/docs/screenshots/rewrite.png"><img src="docs/screenshots/rewrite.png" width="390" alt="AI Rewrite showing a draft request to review trail signs, the Clearer tone, and an empty result pane"></a>
</p>

## Notes and side widgets

On **Home**, choose a note and scroll inside its body to read it. Use the arrow beside the updated time to open it in **Notes**.

Pasting into **Notes** or the pinned note widget uses Buddy’s font and theme colors while keeping emphasis, lists, and web links. Use **Ctrl+Backspace** to delete the previous word or **Ctrl+Delete** to delete the next word.

In **Notes**, select text and use the toolbar for bold, italic, underline, or strikethrough. Use the bullet, numbered-list, or checklist button on a line or a selection of paragraphs. Choose the same list style again to remove it. **Enter** starts the next item, and **Enter** on an empty item ends the list. Click a checkbox, or press **Ctrl+Enter** on its line, to mark the item done or reopen it.

**Widgets** holds the Pomodoro timer, stopwatch, laps, and side-widget pickers. Drag a widget’s bottom edge to adjust its height, or focus its resize handle and press the up or down arrow. Buddy remembers a separate height for each widget.

<p>
  <a href="https://raw.githubusercontent.com/AaronCampbellit/Buddy-Work-Rust/main/docs/screenshots/widgets-current.png"><img src="docs/screenshots/widgets-current.png" width="840" alt="Widgets showing a focus countdown, completed sessions, a stopwatch and lap times"></a>
</p>

### Pin a note or show it as a widget

1. In **Notes**, use the pin on a note’s row to bring it into view in the pinned group at the top of the list.
2. To keep a note beside the clock, select it and choose **Show as widget** below the editor. Collapse the island to see it.
3. Edit the title or body directly in the widget. Press **Ctrl+V** to paste an inline image. Use the open icon to continue editing in **Notes**, where you can also set or remove a reminder.
4. Choose **×** in the widget header to save pending edits and turn the widget off. You can also choose **Hide widget** in Notes.

<p>
  <a href="https://raw.githubusercontent.com/AaronCampbellit/Buddy-Work-Rust/main/docs/screenshots/rich-pinned-note.png"><img src="docs/screenshots/rich-pinned-note.png" width="390" alt="Note widget with an editable title, inline image, map link, compact header controls, and bottom resize handle"></a>
  <a href="https://raw.githubusercontent.com/AaronCampbellit/Buddy-Work-Rust/main/docs/screenshots/pinned-clipboard.png"><img src="docs/screenshots/pinned-clipboard.png" width="390" alt="Pinned clipboard widget showing the map palette and clipboard actions"></a>
</p>

## Media and notifications

**Media** shows the current Windows media session with playback and seek controls. The **notification center** collects recent notifications when Windows access is enabled. The capture shows the empty inbox.

<p>
  <a href="https://raw.githubusercontent.com/AaronCampbellit/Buddy-Work-Rust/main/docs/screenshots/media-playing.png"><img src="docs/screenshots/media-playing.png" width="390" alt="Media with a sample track, artist, playback controls and a dark seek slider"></a>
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

Choose **Show preview** to see the draft inside the studio. Standby, camera input, and output previews also appear there.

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

**General** includes launch at login, the optional Classic Outlook calendar, performance capture, and update checks. Buddy checks for updates at **9 AM** and **1 PM** local time. If it was closed, paused, locked or asleep, it checks once for the latest missed time that day when it resumes. A red dot on the Settings gear means a newer release is available. Select the gear to see the update controls, or choose **Check now** at any time. Downloads and installation are manual. If the GitHub API fails, Buddy checks the public release feed for versioned builds. **Download installer** verifies the SHA-256 digest before saving to Downloads. It enforces a size limit and checks the exact size whenever GitHub supplies it. Choose **Show in folder** to find the installer and run it when ready. **Open release** opens the browser when a verified download is unavailable.

**Appearance** lets you set custom colors, order the tabs, and adjust motion and scale. Island scale runs from 75% to 175% in 5-percentage-point steps.

<p>
  <a href="https://raw.githubusercontent.com/AaronCampbellit/Buddy-Work-Rust/main/docs/screenshots/settings.png"><img src="docs/screenshots/settings.png" width="390" alt="General settings with launch-at-login and performance diagnostics"></a>
  <a href="https://raw.githubusercontent.com/AaronCampbellit/Buddy-Work-Rust/main/docs/screenshots/appearance.png"><img src="docs/screenshots/appearance.png" width="390" alt="Appearance settings with custom color swatches for the accent, background, fields and text"></a>
</p>

**Island** sets the monitor, opening mode, and placement, including the [taskbar pill](#changes-in-beta68). **Notifications** controls preview privacy, grouping, and duration.

<p>
  <a href="https://raw.githubusercontent.com/AaronCampbellit/Buddy-Work-Rust/main/docs/screenshots/settings-island.png"><img src="docs/screenshots/settings-island.png" width="390" alt="Island settings with display, top-center placement and click-to-open mode"></a>
  <a href="https://raw.githubusercontent.com/AaronCampbellit/Buddy-Work-Rust/main/docs/screenshots/settings-notifications.png"><img src="docs/screenshots/settings-notifications.png" width="390" alt="Notification preferences with preview, privacy, grouping and duration controls"></a>
</p>

**AI Rewrite** manages CLI sign-in and rewrite preferences. **Saved files** opens the shelf, changes where Buddy stores copies, and lets you back up or restore Quick Access links.

<p>
  <a href="https://raw.githubusercontent.com/AaronCampbellit/Buddy-Work-Rust/main/docs/screenshots/settings-rewrite.png"><img src="docs/screenshots/settings-rewrite.png" width="390" alt="AI Rewrite settings with CLI sign-in and connection status"></a>
  <a href="https://raw.githubusercontent.com/AaronCampbellit/Buddy-Work-Rust/main/docs/screenshots/settings-files.png"><img src="docs/screenshots/settings-files.png" width="390" alt="Saved files settings with shortcuts for the storage folder and file shelf"></a>
</p>

**Updates and diagnostics** records 15 local samples, one per second. It displays the latest report’s filename, final private memory and working set, process CPU time used between the first and last samples, and the final handle count. Open the reports folder for the full CSV.

<p>
  <a href="https://raw.githubusercontent.com/AaronCampbellit/Buddy-Work-Rust/main/docs/screenshots/diagnostics.png"><img src="docs/screenshots/diagnostics.png" width="390" alt="Updates and diagnostics showing a completed 15-sample capture, its CSV filename, memory, CPU time and handles"></a>
</p>

## Island motion

<details>
<summary><strong>Watch the island open and close</strong></summary>

When you switch tabs, Buddy presents the next page and its toolbar together. Returning to Notes preserves the list and its scroll position when the notes and search are unchanged. You can also select a tab while the island is opening. Buddy opens the last tab you select when the island reaches full width. Closing the island cancels that selection. Either Windows’ animation setting or Buddy’s **Reduce motion** switch can make the transition immediate.

**Opening a pinned note.** The tabs, note text, and inline image fade in as the island expands. You can edit the note directly once it opens. The beta.57 Windows 11 recording shows startup, opening a pinned note, and switching between Notes, Clipboard, Quick Access, Home, and Widgets. [Watch the beta.57 walkthrough](https://github.com/AaronCampbellit/Buddy-Work-Rust/releases/download/v0.1.1-beta.57/Buddy-Walkthrough.mp4)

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

The unsigned [installer][setup] runs under your Windows user account. The app folder uses about 46 MB, including 25 MB of camera files and 12 MB for local OCR. The optional shared Buddy Camera component uses about 27 MB more when registered. These sizes exclude user data.

The [unsigned MSIX][msix] has package version `0.1.1.68`. Organizations can sign and deploy it as an upgrade to `0.1.1.67` using the same package identity.

Windows encrypts saved notes and clipboard history for the current user. OCR runs on your device. Reading other apps’ notifications requires Windows consent, and registering the optional virtual camera can require administrator approval. [Feature permissions](native-rust/README.md#features-and-access)

## Build from source

Build the [app](native-rust/) and [virtual camera](camera/README.md) from this checkout on Windows x64. The camera builds separately because Windows loads its Media Foundation source DLL and Buddy launches its host process. The packager includes both with the app. [Build and packaging instructions](native-rust/README.md#build-and-package-on-windows-x64)

[setup]: https://github.com/AaronCampbellit/Buddy-Work-Rust/releases/download/v0.1.1-beta.68/Buddy-Setup-x64.exe
[portable]: https://github.com/AaronCampbellit/Buddy-Work-Rust/releases/download/v0.1.1-beta.68/Buddy-Portable-x64.zip
[walkthrough]: https://github.com/AaronCampbellit/Buddy-Work-Rust/releases/download/v0.1.1-beta.58/Buddy-Walkthrough.mp4
[release]: https://github.com/AaronCampbellit/Buddy-Work-Rust/releases/tag/v0.1.1-beta.68
[msix]: https://github.com/AaronCampbellit/Buddy-Work-Rust/releases/download/v0.1.1-beta.68/Buddy-x64-unsigned.msix
[checksums]: https://github.com/AaronCampbellit/Buddy-Work-Rust/releases/download/v0.1.1-beta.68/checksums.sha256

[pages-video]: https://github.com/AaronCampbellit/Buddy-Work-Rust/releases/download/v0.1.1-beta.58/Buddy-Workspaces.mp4
