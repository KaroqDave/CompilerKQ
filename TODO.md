# To do

## Roadmap

Steps 1–99 are [done](HISTORY.md#completed-steps). [ROADMAP.md](ROADMAP.md)
has the open ones.

## Open performance goals

Use the [step 76 procedure](HISTORY.md#step-76-release-baselines) and
compare two runs on the same machine. The numbers below are from
[step 99](HISTORY.md#step-99-performance-review).

- [ ] Cut the time of unchanged Redis builds by at least 85% relative to a
      clean build. It fell by 84.3% and 84.8%.
- [ ] Beat tcc on at least three of the five serial builds in both runs.
      kqcc is ahead on Return 42 and the 3,000-function program. stdio
      was 6% slower in one run and 4% faster in the other.
- [ ] Keep BusyBox's shared-header rebuild within 5% of a clean build.
      The two rebuilds took 7.3% and 5.1% longer.

Git and Redis meet the shared-header limit. All three projects save more
than 80% after a single-source edit, and Git and BusyBox more than 85% on
unchanged builds. kqcc beats gcc and clang at `-O0` on all five inputs.
Preserve byte-for-byte object equality, diagnostics and Make dependencies
when improving these times. The [Ripple results](HISTORY.md#step-59-kq-ripple) show how much work
each edit triggered. The [Capsule](HISTORY.md#step-60-kq-capsule)
and [Replay](HISTORY.md#step-61-kq-replay) comparisons cover
specific reuse cases, separate from the two-run speed check.
