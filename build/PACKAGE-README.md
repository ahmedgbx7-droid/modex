# Codex, logged in, on 32-bit Termux (unofficial alpha)

**OpenAI Codex CLI 0.174.0-alpha.9 on 32-bit ARM Android, logged in to your own ChatGPT account.** No API key. Sign in with `codex login --device-auth` (details under Install).

This is a community build for `armv7-linux-androideabi`. OpenAI did not make it and does not support it. "OpenAI", "ChatGPT" and "Codex" are OpenAI's marks.

## There is no sandbox

Android gives this build nothing to sandbox with. A command you approve can read, change or delete anything Termux can, whatever the `sandbox:` line on screen says.

In the read-only and workspace modes this build asks before running shell commands, including harmless ones such as `ls`, and before editing files. These choices remove that protection:

- `--sandbox danger-full-access` (or any full-access mode) runs commands without asking.
- "Don't ask again" saves a rule, and matching commands then run silently.
- Trusting hooks lets them run outside any prompt.

`codex exec` cannot ask anyone, so in the restricted modes it refuses shell commands instead.

## Requirements

A 32-bit ARM Android phone running Termux (the F-Droid or GitHub build), with `openssl` and `ca-certificates`. The binary targets Android API 24 and later, but it has only been run on a Samsung Galaxy A10e with Android 11.

## Install

The package:

```sh
pkg update
apt install ./codex-termux-armv7_0.174.0-alpha.9-2_arm.deb
```

Remove it with `pkg uninstall codex-termux-armv7`.

Or the tarball:

```sh
tar -xzf codex-termux-armv7-0.174.0-alpha.9-2-arm.tar.gz
sh codex-termux-armv7-0.174.0-alpha.9-2/install.sh
```

The installer renames an existing `codex` before copying this one into place. Use one method, not both.

Then sign in with your ChatGPT account, and run `codex` in your project folder:

```sh
codex login --device-auth
```

It prints a link and a one-time code that you can enter in any browser, including the one on the same phone.

## What has been checked

One real phone (Galaxy A10e, Android 11) and the official `termux/termux-docker:arm` image under QEMU. The repository README records which check ran where: https://github.com/tdotlab/codex-logged-in-armv7

## What differs from upstream

The patches are in `patches/`, and this notice is how the modified files are identified.

| Patch | Change |
|---|---|
| 01 | Drops the unused V8 git override; lighter dev-profile settings for building on the phone |
| 02 | Allows a system `protoc` when building |
| 03 | Fixes integer types in file metadata on 32-bit Android |
| 04 | `mxc-sdk` dependency: skips a call that does not exist on Android |
| 05 | `pagable` dependency: corrects a size assertion for 32-bit Android |
| 06 | Asks for approval on Android, which has no sandbox |
| 07 | Falls back to direct tools when a model requires code mode |
| 08 | Does not start the shared background server |
| 09 | Turns off the update check, which cannot update this build |
| 10 | Asks, instead of refusing every command, in folders that are not projects |

## Limits

- Code mode is unavailable (no V8 host). Codex prints a warning and uses direct tools.
- The shared background server is off. Features that depend on it, including remote control and the agents view, are untested.
- No automatic updates.
- MCP servers, resumed sessions, and the code touched by patches 04 and 05 are untested.

## License

Codex is Apache-2.0; see `LICENSE` and `NOTICE`. Licenses of the linked Rust crates are in `third-party-licenses/`.
