# 0128 - An empty media store, and media sessions within the app

**Status:** proposed, 2026-12-02

## Context
Music and video apps use two platform pieces from their first screen:
- **The media store.** They query `MediaStore.Audio`, `Images` and
  `Video` for the device's media. On Android the classes are a module of
  their own (framework-mediaprovider), and the `media` authority is
  MediaProvider's. Andruna's framework build had the module's API only for
  compiling (`jar = "stub"`), so Metro ended with
  `NoClassDefFoundError: MediaStore$Audio$Media`.
- **Media sessions.** Their playback service creates a MediaSession
  (directly, through MediaSessionCompat or through Media3). The session's
  controller drives the player, and lock screens, notifications and
  Bluetooth read it. Andruna had no `media_session` service, so creating a
  session threw a NullPointerException.

Andruna has no shared storage for apps yet: the primary volume is
"removed" (StorageManagerService, D-19). Spec 04-security.md says the media
store is to be served by sysd. Nothing on Windows reads Android sessions
yet.

## Decision
- **The media store's classes** are compiled into framework.jar when
  referenced, as framework-media's are (`aosp/framework/sources.toml`).
  `Intent` names MediaStore, so MediaStore and all its nested classes are
  in. No MediaProvider runs.
- **The `media` authority is the system server's, and empty**
  (`MediaStoreProvider`), as Android's MediaProvider answers on a device
  with no media:
  - a query returns no rows, with the columns asked for (or `_id`);
  - `MediaStore.getVersion` and `getGeneration` answer a fixed version and
    0;
  - insert returns null (no volume to put it on); update and delete change
    nothing; files are never opened.

  When shared storage comes, this provider is where the user's media
  becomes visible, through sysd.
- **`media_session` serves sessions within their app**
  (`MediaSessionService`):
  - `createSession` gives the app a session and its controller.
  - What the session sets (metadata, playback state, queue, extras,
    events, volume) reaches the controllers registered on it.
  - The controller's transport calls, commands and media buttons reach the
    session's callback.
  - Only the session's app may use its controller.
  - `getSessions` and the active-session listeners answer the caller's own
    sessions only.
  - Media keys and Windows' media controls do not reach sessions yet.

## Consequences
- Music and video apps start, and their players run. A library is empty
  until shared storage exists.
- A session's metadata does not show anywhere outside the app; Windows'
  media transport controls are recorded as quality debt.
- Tests: `crates/andruna-sysd/tests/platform_services.rs` (from an app:
  an empty audio query with the asked columns, the version, a session whose
  controller reaches its callback and sees its metadata); the sweep's
  interact stage for Metro and Transistor (Media3).
