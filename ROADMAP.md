# Roadmap

Open steps, in order. Steps 1–75 shipped in v0.1.0 and step 76 recorded
its baselines; see [completed steps](HISTORY.md#completed-steps).
[TODO.md](TODO.md#open-performance-goals) has the performance goals.

When a step is finished, move its entry to [HISTORY.md](HISTORY.md#steps-for-v020)
with a link to its results.

## v0.2.0

Make everyday C builds faster and easier to debug. Track how much work
it takes to run `make CC=kqcc -j8` on upstream projects and publish the
flags and source changes each one still needs.

### Reliability and release

- [ ] **100. Publish v0.2.0.** Update the documentation and changelog,
      automate publication of the tagged binary and checksum, and test
      installation from the public download on clean systems.

## Not planned

- Optimising the generated program. kqcc competes with `gcc -O0` on how
  long compiling takes.
- Other operating systems or processors.
- C++.
