**What this changes and why**



**Checklist**

- [ ] `cargo fmt --check`, `cargo clippy --all-targets --locked -- -D warnings` and `cargo test --locked` pass
- [ ] New behaviour has a test in `tests/run`, `tests/errors` or `tests/suite.rs`
- [ ] For caching changes, incremental objects and diagnostics match clean builds
- [ ] No new dependencies
- [ ] `CHANGELOG.md` is updated, if users would notice the change
