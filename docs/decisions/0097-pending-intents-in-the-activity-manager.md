# 0097 - Pending intents in the activity manager

**Status:** accepted by the maintainer, 2026-12-01 (proposed 2026-12-01)

## Context
`PendingIntent.getActivity` (and getBroadcast, getService) asks the
activity manager for an `IIntentSender` token. Andruna's activity manager
did not implement `getIntentSenderWithFeature`. The call took Android's
unsupported path, the proxy returned null, and `PendingIntent.getActivity`
returned null. Apps put a pending intent into almost every notification
(`contentIntent`), and the notification service (ADR 0096) needs to know
which activity a click should open.

## Decision
- `org.andruna.server.IntentSenders` keeps a token per pending intent,
  holding its type, the creator's package and uid, the request code, the
  intents and the flags. Requests with the same key (type, package,
  request code, `Intent.filterEquals` of the intent) get the same token.
  FLAG_NO_CREATE, FLAG_CANCEL_CURRENT, FLAG_UPDATE_CURRENT and
  FLAG_IMMUTABLE are applied as Android applies them.
- The activity manager implements getIntentSenderWithFeature,
  getIntentSender, cancelIntentSender, getInfoForIntentSender, and
  getIntentForIntentSender (for system callers only, as on Android). An
  app may create pending intents only for its own package.
- The notification service reads the token of a notification's content
  intent in-process. When the token is an activity intent naming one of
  the app's own activities, the click opens that activity.
- Sending a pending intent (`IIntentSender.send`) does nothing yet, because
  the activity manager does not start other activities, deliver broadcasts
  or start services. Each send is counted as a missing function
  (`activity.IIntentSender.send`), so it shows in the app's diagnostics.

## Consequences
- Apps get real PendingIntent objects instead of null.
- An app that sends its own pending intent sees nothing happen until
  activity starts, broadcasts and services exist; the missing-function
  counter reports it.
- Pending intents are lost when the system server ends, as on Android
  when the device restarts.
