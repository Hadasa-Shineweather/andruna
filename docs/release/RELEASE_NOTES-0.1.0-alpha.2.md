# Andruna 0.1.0-alpha.2: release notes (draft)

Not released yet. This draft collects the changes of the next version as
they are merged.

## What's new

- **Send a report without a GitHub account.** **Send report**
  (Diagnostics, and the crash dialog) shows exactly what will be sent,
  with personal data and network addresses replaced and the log optional,
  and after you choose **Send** files it as a public issue on GitHub. The
  manual way (save the report and open GitHub) stays. The button appears
  only when the report service is configured
  ([ADR 0161](../decisions/0161-reports-sent-from-the-app.md)).

## Privacy

- **Privacy.** No telemetry. Andruna makes no network connections of its
  own, except two you start yourself: the map you may open to choose a
  location by hand (its pictures come from OpenStreetMap), and a problem
  report you review and choose to send, which becomes a public GitHub
  issue. Nothing is sent automatically, not even after a crash.
