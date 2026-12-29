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

Data model, rules and prompts live in `crates/palace` and compile for every platform. `crates/core` adds files, processes and network access for the PC, `crates/app` is the Windows app.

The iPhone app in `ios/` works on its own and uses the same core through `crates/mobile`. It needs Xcode 26 or newer, [XcodeGen](https://github.com/yonaskolb/XcodeGen) and the Rust targets for iOS:

```bash
rustup target add aarch64-apple-ios aarch64-apple-ios-sim
ios/build-core.sh           # only before opening the project for the first time
cd ios
xcodegen                    # again after adding or removing files
open Mindpalace.xcodeproj
```

From then on Xcode does the rest: every build first compiles what has changed in `crates/`, and *Product › Archive* gives each archive its own build number.

To run it on your own iPhone, copy `ios/Config/Local.example.xcconfig` to `Local.xcconfig` and enter your team and bundle ID.

## Several devices and your own AI

Optional and self-hosted: the gateway (`crates/gateway`) syncs paired devices end-to-end encrypted and gives them access to an OpenAI-compatible server. It runs as a container or as an agent plugin. See [docs/GATEWAY.md](docs/GATEWAY.md) (German). So far the iPhone app can be paired; the Windows app cannot yet.

Releases: see [docs/RELEASE.md](docs/RELEASE.md).

## License

[MIT](LICENSE) © Moritz Schäfer. The dot-matrix renderer is ported from [Hex](https://github.com/anomalyco/hex) (MIT).
