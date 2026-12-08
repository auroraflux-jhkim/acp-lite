# Contributing

Contributions to `acp-lite` are welcome!

## Prerequisites

- Rust **1.89** or later (2024 edition) with `rustfmt` and `clippy` components
- Optional: [`cargo-deny`](https://github.com/EmbarkStudios/cargo-deny) for checking dependency licenses, bans, sources, and advisories

## Local Checks

Before opening a pull request, make sure all checks pass:

```bash
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo build
cargo test
```

If you modify `Cargo.toml` or `Cargo.lock`, also run:

```bash
cargo deny check licenses bans sources advisories
```

## Pull Request Guidelines

- Keep pull requests focused on a single change or fix.
- Add or update tests for behavioral changes (especially normalizers, CLI exit codes, and session storage).
- Update `README.md` if you change CLI flags, output formats, or public library APIs.
- Ensure CI passes (`fmt`, `clippy`, `test`, MSRV check, and `cargo-deny`).
- By submitting a contribution, you agree that your work will be licensed under the repository's [MIT License](LICENSE).
