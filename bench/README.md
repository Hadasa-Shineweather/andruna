# bench

Benchmarks for the targets in
[docs/spec/05-performance.md](../docs/spec/05-performance.md). Results are
measured on the reference machines and reported with every change that claims
a performance effect.

- [`data-at-rest`](data-at-rest): I/O cost of encrypting app data (plain
  NTFS, EFS, a user-mode XTS-AES layer); results in
  [ADR 0092](../docs/decisions/0092-app-data-encrypted-at-rest.md). Run
  `cargo run --release -- <empty directory>` in that directory (a
  standalone project, not a workspace member).
