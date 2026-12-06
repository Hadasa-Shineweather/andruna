# Andruna 0.1.0-alpha.2: release notes

Released on 2026-12-06. Contents are from main at `9cb77b6`; the installer
numbers are from the signed release candidate built from that commit (see
the [checklist](preview-checklist.md)).

## What's new

- **Send a report without a GitHub account.** **Report a problem**
  (Diagnostics, and **Send report** in the crash dialog) shows exactly
  what will be sent, with personal data and network addresses replaced
  and the log optional, and after you choose **Send** files it as a
  public issue on GitHub. The same dialog can always save the report to a
  file instead. The old way, which opened GitHub in the browser, is gone
  ([ADR 0161](../decisions/0161-reports-sent-from-the-app.md)).

- **A window appears as soon as you click.** Opening an app from the Start
  menu now shows a window at once, in the app's own colors and with its
  icon, while Andruna and the app start behind it; the app's first screen
  then takes its place without a jump. Before, nothing showed for about
  three seconds when Andruna was not running yet, and people clicked
  twice. Closing that window cancels the start
  ([ADR 0165](../decisions/0165-starting-window.md)).
- **The title bar takes the app's color.** The title bar above an app now
  has the color the app gives its status bar, or its main theme color, with
  black or white text and buttons chosen for contrast. Apps without such a
  color keep the Windows look. To get the Windows look for every app, turn
  off **Title bar in the app's color** in Settings
  ([ADR 0166](../decisions/0166-title-bar-in-the-app-color.md)).
- **Apps are no longer cut off under the title bar.** An app's window now
  starts below the title bar, as a Windows program's does. Apps that draw
  edge to edge used to put their top bar under the title bar, where part
  of it was hidden
  ([ADR 0163](../decisions/0163-app-window-below-the-title-bar.md)).
- **Minimize, maximize and close work in a maximized window.** In a
  maximized app window these three buttons did not react to the mouse;
  they do now, and the maximize button offers Snap Layouts there too.
- **Apps open in your language.** Android's languages now follow the
  preferred languages you set in Windows, in the same order, so an app
  that has Hebrew opens in Hebrew, right to left, on a PC whose first
  language is Hebrew. An app with a language choice of its own keeps what
  you chose in it. The Andruna app follows the same Windows setting
  ([ADR 0139](../decisions/0139-system-services-apps-ask-for-by-name.md)).
- **Links open in your browser.** A web link, an e-mail address, a phone
  number or a store link that no Android app handles now opens in the
  Windows program registered for it (your default browser, your mail
  program). Before, apps said that no browser is installed, or crashed.
  Only an app you are using can open a link, and Andruna refuses link
  types that could run a script or open a file on your PC
  ([ADR 0160](../decisions/0160-uri-handoff-between-android-and-windows.md)).
- **Windows Hello.** An app that asks you to confirm it is you (a
  fingerprint, a face or the screen lock) now shows Windows Hello's own
  dialog over its window, and apps can keep keys that work only after
  that confirmation. You need a Windows Hello PIN set up in Windows
  ([ADR 0169](../decisions/0169-windows-hello-for-biometrics-and-user-bound-keys.md)).
- **PDF documents inside apps.** Apps that show PDF documents in their
  own viewer (invoices, tickets, manuals, statements, through Android's
  `PdfRenderer`) now show the pages inside the app, as on a phone.
  Before, such apps could not show the document
  ([ADR 0168](../decisions/0168-pdf-rendering-with-pdfium.md)).
- **The camera in more apps.** Apps that use Android's newer camera
  interface (Camera2, and CameraX which builds on it) now see your PC's
  cameras: live preview, analysing frames and taking pictures, after you
  allow the camera as before
  ([ADR 0156](../decisions/0156-camera2-on-the-pcs-cameras.md)).
- **An image from your PC in place of the camera.** Apps that photograph
  a cheque or a document can get an image file you choose instead of a
  picture from the camera, also on a PC without a camera. Turn on
  **Allow choosing an image from the PC instead of taking a photo** in
  Settings (off by default); Andruna then asks when an app opens a camera.
  Some apps check that a live camera is used and will still refuse
  ([ADR 0175](../decisions/0175-an-image-chosen-in-place-of-a-camera.md)).
- **Installing an app shows what it is doing.** The install dialog names
  each step and how far it is, and **Cancel** stops the install and
  removes what it wrote.
- **Set an app as installed from Google Play.** Some apps refuse to start
  unless Google Play installed them. On an app's page, **Set as installed
  from Google Play** tells that app that Google Play installed it. It
  cannot change checks made on Google's servers (Play Integrity, licence
  checks), so apps that rely on them, such as most banking and payment
  apps, will still refuse. A few apps may be set for everyone by a list
  Andruna keeps, which you can turn off per app. Changing the setting
  sends an anonymous report (see Privacy below,
  [ADR 0174](../decisions/0174-installer-of-record-set-by-the-user.md)).

- **Less memory per app.** Each app process, and Andruna's system
  server, now uses about 60 to 70 MiB less private memory than in
  0.1.0-alpha.1: the code and read-only data of Android's libraries and
  of an app's compiled code are shared between processes instead of
  copied into each, and the symbol tables of those libraries are kept
  once in a compact form
  ([ADR 0171](../decisions/0171-shared-views-for-elf-segments.md)).
  On top of that, Android's start-up work on its preloaded classes is now
  done once by Andruna instead of in every app, which saves about 10 MiB
  more per app and in the system server, measured on three apps
  ([ADR 0173](../decisions/0173-boot-image-shared-pages.md)).

## Fixed

- **Text in Hebrew reads right to left.** Dialogs and pages of the
  Andruna app that mix Hebrew with English words (report a problem,
  suggest a feature and others) now read right to left in Hebrew, and the
  installer's terms page in Hebrew is right-aligned. Page titles no longer
  break inside a word in a narrow window.
- An app could close when Windows' graphics shader compiler failed on one
  of its drawings, because Andruna gave Windows wrong limits for the app's
  thread stacks, so the compiler's own error handling could not run.
- The Andruna app could close when **Send report** was chosen in a crash
  dialog while its main window was not open, and the report was lost.
- A web page inside an app could stay blank because a helper process of
  Microsoft Edge WebView2 stalled when it started.
- Removing Andruna now also removes the Windows sandbox profiles of its
  apps; profiles left behind by an earlier failed install or removal are
  cleaned up the next time Andruna starts
  ([ADR 0162](../decisions/0162-appcontainer-profile-ledger.md)).
- When an app opens its own window (the `window_owner=app` setting), apps
  that draw their screen stopped right at start because they got no
  display refresh timing. They now get it from the app's own window
  ([ADR 0172](../decisions/0172-app-owned-window.md)).
- With the same setting, apps that draw their screen also closed right
  after start, because their window's drawing area never reached them, and
  Andruna's log reported the app's own window as an extra window. Apps now
  draw into their window, and the log no longer names it.

## Good to know

- **Signing in through the browser does not return to the app yet.** A
  sign-in that opens the browser and should come back to the app stays in
  the browser.
- **A mouse click on a button in a web page may not register.** In the
  web pages of some apps, clicking a button with the mouse may do
  nothing, while touching it on a touch screen works. A fix is in
  progress.
- **Windows Hello always offers the PIN.** An app that asks for a
  fingerprint or a face only may get a PIN instead, because Windows'
  dialog cannot leave the PIN out. Apps that insist on a "strong"
  biometric are told this PC has none.
- **Camera limits.** No video recording, autofocus control, flash or
  zoom; pictures carry no orientation information.
- **Starting window.** An animated start icon shows its first frame only,
  and the taskbar button may blink once when the app's first screen takes
  over.
- **Apps that own their window (preview, off by default).** With the
  preview setting that lets an app's own process draw its window, opening
  an app from anywhere (the Start menu, a notification, the Andruna
  library) shows its start window at once, the app's first screen takes
  its place in the front, and opening an app that already runs brings its
  window forward. The usual way, where Andruna draws the window, stays the
  default ([ADR 0172](../decisions/0172-app-owned-window.md)).

## Privacy

- **Privacy.** No telemetry. Andruna makes no network connections of its
  own, except three that follow something you do: the map you may open to
  choose a location by hand (its pictures come from OpenStreetMap), a
  problem report you review and choose to send, which becomes a public
  GitHub issue, and the short report below when you change the "installed
  from Google Play" setting. Problem reports are never sent automatically,
  not even after a crash.
- **The promise changed: one automatic report.** Until now Andruna
  promised that nothing is sent automatically. Now, when you turn the new
  **Set as installed from Google Play** setting on or off for an app, or
  try it when Andruna suggests it, Andruna sends a short report without
  asking each time: the app's package name, version code and signing
  certificate fingerprint, the Andruna version, how the setting was
  changed, the signs Andruna saw and whether the app then started. It
  carries no name, account, device identifier, log or app content, and is
  published, grouped per app and version, as a public GitHub issue. We
  made this change so that Andruna learns which apps need the setting and
  can set them for everyone. It cannot be turned off; if you do not want
  it, do not use the setting. The installer shows these terms before
  installing ([Terms](../user/en/terms.md),
  [ADR 0174](../decisions/0174-installer-of-record-set-by-the-user.md)).
