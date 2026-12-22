# Modex 0.1

A modified OpenAI Codex CLI (0.179.0) for 32-bit ARM Termux. Not an OpenAI release.
**There is no sandbox**: a command you approve can do anything Termux can.

## Install

    pkg install openssl
    apt install ./modex_0.1-1_arm.deb
    modex login --device-auth
    modex

It installs as `modex` and leaves an existing `codex` in place. Both use `~/.codex`.

## What Modex adds

- Tools: battery, temperature, system info, notification, speech (install `termux-api` and the Termux:API app).
- Commands: `/dibs`, `/ext`, `/phone`.
- Extensions with the Dibs C ABI: put `name.so` in `~/.codex/modex/extensions`, then `/ext enable name`. An enabled extension runs with all of Modex's permissions.
- The input-box icon needs a Nerd Font; set `MODEX_ICON` to change it, or to an empty value to hide it.

Build an extension on the phone:

    mkdir -p ~/.codex/modex/extensions
    clang++ -shared -fPIC -std=c++17 time.cpp -o ~/.codex/modex/extensions/time.so

## Limits

Code mode is unavailable. It does not update itself. Not yet tested on a device.

Licenses: LICENSE (GPL-3.0), LICENSE-APACHE, NOTICE and third-party-licenses/.
