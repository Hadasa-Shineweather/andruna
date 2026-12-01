# 0096 - The notification service forwards notifications on sysd's control channel

**Status:** proposed, 2026-12-01

## Context
ADR 0033 built the Windows side of notifications: sysd's event stream
carries NotificationPosted and NotificationRemoved events, and the
manager shows them as Windows app notifications, also without a window.
It left the producer open: nothing on the Android side posted. An app
posts through `NotificationManager`, which calls the `notification`
service (INotificationManager) in the system server. The service needs a
way to sysd. Options:

| Option | Cost |
| --- | --- |
| The broker channel (ADR 0073) | A request and reply protocol with a golden file per kind; a notification needs no reply |
| A Binder service of sysd | A second path between the two processes for one event |
| A reply line on the control channel (ADR 0051) | Lines are words separated by spaces, so free text and the icon need an encoding |

## Decision
- `org.andruna.server.NotificationManagerService` implements the
  `notification` service: posting and cancelling, the app's active
  notifications, notification channels and channel groups, and the
  queries apps make on start (zen mode, bubbles, policy access, delegates)
  with the answers of a device without those features.
- A posted notification is one reply line on the control channel, and a
  cancelled one is another (`NotificationCodec`):
  `notify <package> <id> <tag> <channel> <importance> <activity> <title> <text> <icon>`
  and `unnotify <package> <id> <tag>`. The free-text words are their UTF-8
  bytes in hex (`-` when empty); the icon is a PNG in hex or `-`. Title,
  text and ids are cut to fixed lengths, and an icon over 64 KiB is left
  out. Hex keeps the line format as it is (one line, words) at the cost of
  doubling the bytes, which is small for these sizes.
- sysd parses the lines (`framework::parse_reply`) and publishes the
  events. The NotificationPosted event gains three fields after the six it
  had: the channel's importance, the activity, and the icon. Readers take
  them when the body has them, so either side may be older.
- The manager does not show IMPORTANCE_NONE. IMPORTANCE_LOW and MIN are
  shown without sound. The icon is the notification's logo. A click runs
  `andruna-launch <package>/<activity>` when the content intent names one
  of the app's activities (ADR 0097), else `<package>`.
- An app's notifications are shown only while it holds
  POST_NOTIFICATIONS, which is Android's per-app switch
  (`areNotificationsEnabled` reads the grant). For an app targeting
  Android 8 or later, a notification on a channel that does not exist, or
  on a blocked channel, is dropped, as Android does.
- The icon is sent only when that is cheap: an icon made from PNG data, or
  a bitmap compressed in the system server. A resource icon, the usual
  small icon, would need the app's resources loaded in the system server,
  so it is not sent yet and the notification shows the Andruna logo.

## Consequences
- Channels and active notifications are kept in memory: they are lost when
  the system server ends. Apps create their channels at every start, so
  this affects only notifications still on screen.
- Actions, inline reply, progress, grouping, per-app sources in Windows
  settings and ongoing notifications are not mapped yet (ADR 0033).
- Toasts (`enqueueToast`, `enqueueTextToast`) still take Android's
  unsupported path.
- Tests: the codec's lines are a golden file
  (crates/andruna-sysd/tests/golden/v1-notify.txt) that the Java host test
  writes and sysd's parser test reads. The event's new fields are in the
  events golden, which the Rust and C# codecs both check. No test yet
  posts a notification from an app in a running guest.
