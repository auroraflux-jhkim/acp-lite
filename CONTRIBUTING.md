# Contributing

Contributions to `acp-lite` are welcome!

## Prerequisites

- Rust **1.89** or later (2024 edition) with `rustfmt` and `clippy` components (configured in `rust-toolchain.toml`)
- Optional: [`cargo-deny`](https://github.com/EmbarkStudios/cargo-deny) and [`cargo-audit`](https://rustsec.org/) for checking dependency licenses, bans, sources, and advisories

## Local Checks

Before opening a pull request, make sure all checks pass:

```bash
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test
```

If you modify `Cargo.toml` or `Cargo.lock`, also run:

```bash
cargo deny check
cargo audit
```

## Pull Request Guidelines

- Keep pull requests focused on a single change or fix.
- Follow the crate lint policy (`unsafe_code = "forbid"`, `clippy::pedantic`, no `unwrap`/`expect`/`panic` in non-test code, doc comments on public items).
- Add or update tests (including doc-tests for public APIs) for behavioral changes.
- Update `README.md` and `CHANGELOG.md` if you change CLI flags, output formats, or public library APIs.
- Ensure CI passes (`fmt`, `clippy`, `test`, MSRV check, and `cargo-deny`).
- By submitting a contribution, you agree that your work will be licensed under the repository's [MIT License](LICENSE).
