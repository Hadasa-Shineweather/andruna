# 0102 - Binder: parked reads and adaptive spinning

**Status:** accepted by the maintainer, 2026-12-01 (proposed 2026-12-01)

## Context
A Binder round trip had six wake-ups:

1. The client guest thread wakes its broker thread (in sysd).
2. That broker thread wakes the server thread's broker thread (an
   in-process condition variable).
3. That broker thread wakes the server guest thread.
4. to 6. The same on the way back.

With spinning (each waiting side spins up to 30 us before it sleeps, while
its lane had a message in the last 2 ms), p50 was about 6 us. That meets
the 20 us target ([05-performance](../spec/05-performance.md)). Without
spinning p50 was about 25 us. Spinning is the shipped default, so its cost
matters:

- With calls back to back, a call cost about the same CPU time either way
  (28 to 45 us against 31 us, three processes together).
- With calls about 1 ms apart, every waiting side spun its full budget
  after each call, because the lane counted as busy, though the peer was
  not about to answer. A call then cost 210 to 370 us of CPU against 85 to
  140 us without spinning.

## Decision
- **Parked reads.** A broker thread no longer blocks in the broker while its
  guest thread waits for work. `Broker::write_read_park` processes the
  write and, when the read would wait, parks the thread with a sink: the
  guest's lane.
  - The thread that gives the parked thread work runs the read in its
    place, under the broker's lock. It writes the `BR_*` stream into that
    lane and wakes the guest directly. The receiver's broker thread waits
    for the guest's next request instead.
  - The hop between two broker threads is gone: four wake-ups per round
    trip instead of six, and none of them is a broker thread woken only to
    pass work on.
  - Parked threads that got work are completed once the operation that
    gave it is finished (`flush_kicks`, before the lock is released), so
    never with half-built state.
  - A lane's thread unparks before its lane is unmapped.
  - The blocking `write_read` stays for in-process callers.
- **Adaptive spinning.** A waiting side spins (for at most the existing
  budget, 30 us, still never on fewer than four logical processors) only
  when its last wait of the same kind ended within that budget. Otherwise
  it sleeps at once.
  - Kinds are kept apart because their lengths differ:
    - A guest call that writes commands (a transaction waits for its reply,
      a reply for its `BR_TRANSACTION_COMPLETE`) versus a plain read (a
      looper waiting for work).
    - The broker's wait after an answered call versus after a parked read.
  - A sleeping wait counts with its wake-up, so a quick peer turns spinning
    back on after one call. A peer that answers late (sparse calls, a
    looper with nothing to do, a peer that is not running) turns it off.
  - This replaces "a message in the last 2 ms".
  - `ANDRUNA_BINDER_SPIN_ADAPT=0` spins on every wait as before, and
    `ANDRUNA_BINDER_SPIN_US` still sets the budget (0: no spinning). Both
    are for measurements.

## Consequences
Measurements are in [binder.md](../plan/phase2/binder.md#wake-ups-cpu-and-the-spin-default-adr-0102).
Two processes, the broker in a third:

- **Back to back:** p50 stays about 6 us (100 bytes). The CPU time per call
  is that of spinning on every wait.
- **Calls about 1 ms apart:** CPU per call is 94 to 180 us, against 211 to
  289 us spinning on every wait and 86 to 141 us not spinning.
- **Idle:** no CPU.
- **Without spinning:** the round trip p50 goes from about 25 to about
  21 us on a lightly loaded machine, and it costs less CPU (21 to 24 us per
  call against 31). The 20 us target is still not met without spinning,
  because four cross-process event wake-ups of about 5 us each remain.
- Fewer wake-ups would need the broker in the guest process or shared
  wait queues across processes; not planned.
- Not tried: thread priority and affinity hints, and keyed events.
  `WaitOnAddress` does not wait across processes.
