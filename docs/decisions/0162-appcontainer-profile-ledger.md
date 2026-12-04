# 0162 - A ledger of AppContainer profiles

**Status:** accepted, 2026-12-04

## Context
Every package runs in an AppContainer whose profile (ADR 0007) is named
`Andruna.<hash>` from the package and a per-install salt kept in the data
directory. A profile lives in the user's registry
(`HKCU\...\AppContainer\Mappings`) and in `%LOCALAPPDATA%\Packages`, outside
the data directory. Only `uninstall` deleted it. Test runs that crashed,
were killed or timed out, and every deleted data directory (a test's
temporary directory, `out\`, the user's `%LOCALAPPDATA%\Andruna`) left their
profiles behind: one development PC had about 1,900 of them. Each one is a
registry key and an almost empty folder: registry and folder hygiene, not
disk space.

## Decision
- **A ledger.** Before `CreateAppContainerProfile`, sysd records the
  profile name, the package, the creation time and the data directory in
  two ledgers: the data directory's (`system\appcontainer-profiles\`) and
  the user's (`%LOCALAPPDATA%\AndrunaProfiles\`, beside and not inside the
  data directory, so it outlives a deleted one). One small file per profile,
  written to a temporary name and renamed, so a crash leaves no partial
  entry and concurrent installs do not race. A profile that cannot be
  recorded is not created. `uninstall` removes the entries after it deleted
  the profile.
- **Reconcile at sysd start**, on a thread of its own, off the start path.
  A ledger entry's profile is deleted when its data directory no longer
  exists (on a volume that is there), or when the data directory exists and
  none of its installed packages (`packages.json`, hand-installed records,
  the system server's salt) has that profile name and the entry is older
  than ten minutes. A profile in no ledger, one whose data directory's
  records cannot be read, and one on a missing volume are never touched.
  `andruna-sysd --reconcile-profiles [--root]` runs the same now.
- **Uninstaller.** When the user removes Andruna's data, the uninstaller
  runs `andruna-sysd --remove-profiles` before it removes the folder: every
  profile of the data directory's ledger, of the user's ledger entries that
  name it, and of its installed packages (also those made before ledgers).
- **Tests.** Test data directories live in
  `%TEMP%\andruna-t\<pid>-<start time>\<tag>`; the process directory holds a
  marker file. The first test data directory a test process asks for sweeps
  the marked directories whose process no longer runs: their profiles, then
  the directories. A killed or crashed run is cleaned by the next one.
- **The leftovers made before ledgers** are removed once with
  `cargo xtask clean-profiles` (dry run by default, `--apply` to delete). It
  protects every profile of a package of a data directory it can find, ledger
  entries whose data directory exists, and profiles in use or written in the
  last 30 minutes; it deletes only `Andruna.<32 hex>` profiles (and the
  fixed profile of spike S7) that match none.

## Consequences
- A new directory, `%LOCALAPPDATA%\AndrunaProfiles`, per user. The NSIS
  uninstaller leaves it (it may name data directories of other installs).
- Reconcile reads each data directory's package records once per start;
  the ledger holds one entry per installed package, so the cost is small and
  measured in the `profile_ledger_reconciled` log event.
- A data directory moved elsewhere by hand keeps its local ledger; sysd
  started on it writes the new path into the user's ledger, so the moved
  packages keep their profiles. Started first on another data directory,
  sysd sees the old path as deleted and deletes those profiles; the moved
  packages then fail to start until reinstalled. Moving the data directory
  is not supported today.
