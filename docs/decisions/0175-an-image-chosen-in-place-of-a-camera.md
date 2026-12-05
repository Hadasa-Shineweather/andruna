# 0175 - An image chosen by the user in place of a camera

**Status:** accepted by the maintainer, 2026-12-06

## Context
A PC often has no camera, and when it has one it faces the user and its
picture is poor. Apps that photograph a document (a cheque deposit, an ID
scan, a receipt) cannot work: they need a sharp, flat picture of paper,
and many offer no way to choose a file instead. The PC's cameras reach
apps through sysd (ADR 0151, ADR 0156): sysd produces every frame the
legacy API, Camera2 and CameraX receive. Rules 1 to 3 of the compatibility
policy forbid replacing the operation or inventing a camera, so offering a
file as a camera needs the maintainer's decision.

## Decision
The maintainer decided on 2026-12-06 that the user may choose an image file
from the PC in place of a camera, as a setting that is off by default. It
is the one decided exception to rules 1 to 3 (the compatibility policy,
"An image chosen by the user in place of a camera").

- **The setting.** The management app's Settings page, Camera section:
  "Allow choosing an image from the PC instead of taking a photo". Off by
  default. sysd stores it in its data folder and reads it at every camera
  use, so a change applies to the next camera use: the next open, and the
  camera list of an app process started after the change (a process lists
  the cameras once, as on Android). While it is off nothing changes:
  cameras are exactly the PC's.
- **One more camera while it is on.** The camera list gains "Andruna
  image": its id comes after the PC's cameras, it faces back, has fixed
  focus and no flash. It exists on a PC with no camera at all, so
  `android.hardware.camera` and `android.hardware.camera.any` are declared
  while the setting is on (the system server reads the features when it
  starts, ADR 0138). Its sizes are 2592x1944, 1920x1080, 1280x960,
  1280x720 and 640x480, at up to 30 frames a second; its other
  characteristics are those of a LEGACY camera as ADR 0156 lists them.
- **The question.** Opening "Andruna image" asks the user to choose an
  image with Windows' file picker. Opening a PC camera asks once per open:
  "<App> wants to use the camera." with "Use the camera", "Choose an
  image" and "Cancel". The answer holds until the app closes the camera: a
  new size, a picture or a restarted preview keep it. Cancel, in the
  question or in the picker, fails the open with Android's own camera
  error (the legacy API's "Fail to connect to camera service" or
  "Camera initialization failed", Camera2's `CameraAccessException`); it
  is not asked again by itself. The `CAMERA` permission is still required
  and asked for as today (ADR 0151), before the question.
- **Who asks.** The question and the picker are system dialogs shown by
  the management app for sysd (ADR 0070), never by the app's process. The
  app never gets the file or its path, only frames.
- **The image source, in sysd's camera broker.** A capture is either a
  Media Foundation device or a decoded image. Windows Imaging Component
  decodes the file (JPEG, PNG, BMP, GIF, WebP, and HEIC when its codec is
  installed) and applies its EXIF orientation. sysd scales it into the
  configured size with its shape kept, centred on black, converts it to
  NV12 and sends it as a steady stream at the stream's rate, so preview,
  analysis (ImageAnalysis, barcode or edge detection) and capture all see
  it. A picture (`takePicture`, a Camera2 JPEG still) is encoded from that
  frame at the requested size by WIC, as for a PC camera. A file larger
  than 32 MiB, a file WIC does not decode as an image, and a file inside
  Andruna's own data folders (the apps' data) are refused; the open then
  fails as for Cancel.
- **Why sysd.** Frames are already produced there for every API, so the
  legacy API, Camera2 and CameraX get the image with no change in the app
  process, and the file is read outside the app's AppContainer.

## Honesty limits
- The app is told the frames come from a camera named "Andruna image" (or
  from the PC camera it opened). It is not told they come from a file.
  This is the exception to rules 1 to 3, and the setting is off until the
  user turns it on.
- Apps that check liveness (a moving face, several frames that differ) or
  that rely on Play Integrity still refuse. The setting's text says so.

## Consequences
- Apps that photograph documents work on a PC without a camera, or with a
  camera that cannot take a sharp picture of paper, when the user turns
  the setting on and chooses a scan or a photo.
- A camera open can wait for two dialogs (the permission, then the
  question or the picker); apps already wait for the permission dialog.
- `ACTION_IMAGE_CAPTURE` with no camera app to handle it is out of scope
  here.
- Tests: sysd unit tests for the image source (EXIF orientations, the
  letterbox, NV12 against a known image, the size cap, a non-image) and
  for the answer kept until close and Cancel; the camera list and the
  features with the setting on and off and with no PC camera; the guest
  tests `crates/andruna-sysd/tests/camera2_app.rs` and `camera_app.rs`
  answer the question and the picker through sysd's dialog queue, as the
  permission dialog is answered.
