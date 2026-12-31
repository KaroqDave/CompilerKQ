# To do

## Roadmap

Steps 1–75 shipped in v0.1.0. The [v0.2.0 roadmap](ROADMAP.md#v020)
covers steps 76–100. Step 77 will profile incremental builds of Git,
Redis and BusyBox against the [v0.1.0 baselines](HISTORY.md#step-76-release-baselines).

## Open performance goals

Use the [step 50 protocol](HISTORY.md#step-50-measurements) and
compare two runs on the same machine. [Step 76](HISTORY.md#step-76-release-baselines)
ran one project at a time on CPU 4 of a Ryzen 9 9950X3D under WSL2.

- [ ] Cut elapsed time by at least 85% for unchanged builds and 80%
      after a single-source edit on Git, Redis and BusyBox, relative
      to each clean build. Step 76 measured savings of 69–72% and
      68–71% respectively, rounded to the nearest percentage point.
- [ ] Beat tcc on at least three of the five serial builds in both runs.
      Target Return 42, stdio and the 3,000-function program while
      staying ahead of gcc and clang at `-O0` on all five.
      In step 76, only Return 42 beat tcc. kqcc beat gcc and clang
      at `-O0` on all five inputs twice.
- [ ] Keep Git's shared-header rebuild within 5% of a clean build.
      The two rebuilds took 25.7% and 19.6% longer.
- [ ] Keep BusyBox's shared-header rebuild within the same 5% limit.
      The two rebuilds took 18.9% and 22.4% longer.

Redis met the shared-header limit. All three projects met the earlier
unchanged and single-source targets. Preserve byte-for-byte object
equality, diagnostics and Make dependencies when improving these times. The
[Ripple results](HISTORY.md#step-59-kq-ripple) show how much work
each edit triggered. The [Capsule](HISTORY.md#step-60-kq-capsule)
and [Replay](HISTORY.md#step-61-kq-replay) comparisons cover
specific reuse cases, separate from the two-run speed check.
