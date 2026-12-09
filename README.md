<img src="assets/icon.svg" width="64" height="64" alt="">

# Mindpalace

Capture thoughts and tasks quickly; AI (Claude Code, Codex or a local model) turns them into tidy entries sorted by topic. Native Windows app written in Rust with [GPUI](https://www.gpui.rs). Your data stays local.

## Install

Download `Mindpalace-Setup-<version>.exe` from [Releases](https://github.com/MosesCommitsFraud/mindpalace/releases). The app updates itself.

## Build

```bash
cargo run -p mindpalace     # needs Rust and CMake
cargo test
```

Releases: see [docs/RELEASE.md](docs/RELEASE.md).

## License

[MIT](LICENSE) © Moritz Schäfer. The dot-matrix renderer is ported from [Hex](https://github.com/anomalyco/hex) (MIT).
