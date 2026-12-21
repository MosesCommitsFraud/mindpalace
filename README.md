<img src="assets/icon.svg" width="64" height="64" alt="">

# Mindpalace

Capture thoughts and tasks quickly; AI (Claude Code, Codex or a local model) turns them into tidy entries sorted by topic. Native Windows app written in Rust with [GPUI](https://www.gpui.rs). Your data stays local.

## Install

Download `Mindpalace-Setup-<version>.exe` from [Releases](https://github.com/MosesCommitsFraud/mindpalace/releases). The app updates itself.

## Share an entry

Choose **Copy Mindpalace link** in the entry menu and paste the link into a message. The recipient can open it with an installed Windows version that supports sharing. If the mail or chat app displays plain text, copy the link and choose **Import from the clipboard** in Mindpalace (Ctrl+Shift+V in the main view).

Review the content and destination topic, then click **Add**. This creates an independent copy. Tasks and subtasks start open. The link contains the title, text, bullet points or subtasks, due date and priority. Local folders, assignees, reminders, recurrence and original capture notes stay private. Anyone with the link can read its contents. No server is involved, so a sent link cannot be revoked.

## Build

```bash
cargo run -p mindpalace     # needs Rust and CMake
cargo test
```

Releases: see [docs/RELEASE.md](docs/RELEASE.md).

## License

[MIT](LICENSE) © Moritz Schäfer. The dot-matrix renderer is ported from [Hex](https://github.com/anomalyco/hex) (MIT).
