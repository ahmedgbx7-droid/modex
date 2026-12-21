# Codex, logged in, on a 32-bit phone.

**OpenAI Codex CLI running in Termux on 32-bit ARM Android, logged in to your own ChatGPT account.** You sign in, the models answer, and Codex works on files on the phone. No API key.

A binary that only starts up is not much use. Here the whole path has been run: `codex login --device-auth`, approve the code in a browser, then live turns with the account's models.

| This release, logged in (emulated Termux) | On the actual phone |
|---|---|
| ![Codex 0.174.0-alpha.9 answering armv7l after a command was approved](docs/screenshots/emulator-session.png) | ![Codex answering a message on a Samsung Galaxy A10e](docs/screenshots/phone-chat.png) |
| Terminal capture of this version under QEMU, rendered to an image. | Screenshot from a Galaxy A10e running this version (revision 1). |

This is an unofficial community alpha. OpenAI did not make it and does not support it.

## Install

You need Termux (the F-Droid or GitHub build) on a 32-bit ARM Android device. Download the `.deb` from [Releases](../../releases), then:

```sh
pkg update
apt install ./codex-termux-armv7_0.174.0-alpha.9-2_arm.deb
```

Sign in with your ChatGPT account:

```sh
codex login --device-auth
```

It prints a link and a one-time code. Open the link in any browser, including the one on the same phone, enter the code, and then run `codex` in your project folder. Usage counts against your account's Codex limits.

A tarball with an installer script is on the same release page. Use one method, not both. Remove the package with `pkg uninstall codex-termux-armv7`.

## Read this first: there is no sandbox

Android gives this build nothing to sandbox with. A command you approve can read, change or delete anything Termux can, whatever the `sandbox:` line on screen says.

In the read-only and workspace modes Codex asks before running shell commands, including harmless ones such as `ls`, and before editing files. A full-access mode, "don't ask again", or trusting hooks removes that protection. `codex exec` cannot ask, so in the restricted modes it refuses shell commands.

## What has been checked

These are results for this release (revision 2) unless a cell says otherwise.

| Check | Emulated Termux (QEMU, `termux/termux-docker:arm`) | Galaxy A10e, Android 11 |
|---|---|---|
| Package install | clean install with revision 1, then upgrade | upgrade from revision 1 |
| Fresh device-code sign-in | yes, with revision 1 | not repeated; used the sign-in already on the phone |
| Model list and live turns | yes | yes |
| Approval before shell commands | yes, in a folder with no trust setting | yes |
| Approval before file edits | yes, in a folder with no trust setting | yes |
| `codex exec` refusing a command | yes | yes |
| Tarball installer | revision 1, clean system | not run |

Revision 1 was never published. Revision 2 adds patch 10, which changes approval defaults only.

## Limits

Code mode is unavailable (no V8 host), so Codex prints a warning and uses direct tools. The shared background server is off, which leaves remote control and the agents view untested. There are no automatic updates. Plugins enabled on your account may bring MCP servers that cannot start on Android; Codex shows a warning for each. Working MCP servers, resumed sessions and the code touched by patches 04 and 05 are untested. The binary targets Android API 24 and later, but Android 11 is the only version it has run on, outside emulation.

## What differs from upstream

Built from [openai/codex](https://github.com/openai/codex) tag `rust-v0.174.0-alpha.9`. The sign-in code is not patched.

| Patch | Change |
|---|---|
| [01](patches/01-Cargo.toml.patch) | Drops the unused V8 git override; lighter dev-profile settings |
| [02](patches/02-build.rs.patch) | Allows a system `protoc` |
| [03](patches/03-unix.rs.patch) | Fixes integer types in file metadata on 32-bit Android |
| [04](patches/04-dispatch.rs.patch) | `mxc-sdk` dependency: skips a call that does not exist on Android |
| [05](patches/05-pagable_arc.rs.patch) | `pagable` dependency: corrects a size assertion for 32-bit Android |
| [06](patches/06-exec_policy.patch) | Asks for approval on Android, which has no sandbox |
| [07](patches/07-tool-mode.patch) | Falls back to direct tools when a model requires code mode |
| [08](patches/08-android-daemon.patch) | Does not start the shared background server |
| [09](patches/09-android-updates.patch) | Turns off the update check, which cannot update this build |
| [10](patches/10-android-approvals.patch) | Asks, instead of refusing every command, in folders that are not projects |
| [11](patches/11-hooks-review-dismissal.patch) | Revision 3: remembers a dismissed hooks review until a hook changes |
| [12](patches/12-android-frame-rate.patch) | Revision 3: caps terminal redraws at 30 fps on Android |
| [13](patches/13-android-log-level.patch) | Revision 3: keeps the diagnostic database at INFO on Android |
| [14](patches/14-notify-on-process-exit.patch) | Revision 3: tells the model when a background command exits (off by default) |

Revision 3 has not been released or run on a device. GitHub Actions builds it as an untested prerelease named `ci-codex-…`; the checks above do not cover it.

To rebuild it yourself, see [BUILD.md](BUILD.md).

## License

Codex is Apache-2.0; see [LICENSE](LICENSE) and [NOTICE](NOTICE). Release packages include the license files of the linked Rust crates. "OpenAI", "ChatGPT" and "Codex" are OpenAI's marks, used here to say what this software is.
