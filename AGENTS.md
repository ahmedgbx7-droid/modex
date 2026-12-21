# Repository guidance

README.md is the product page and the record of what was checked; BUILD.md is the recipe. `build/` holds the scripts, `patches/` the source changes (listed in `patches/patches.json` and in both READMEs).

Keep claims tied to evidence: say which device or emulator and which package revision a check ran on. The Android build has no sandbox; never describe it as sandboxed. Do not commit credentials, personal paths, binaries or build caches, and strip personal details from screenshots.

Bootstrap work (Termux bootstrap for renamed apps, `bootstrap/` and the two bootstrap workflows) is documented in [`docs/BOOTSTRAP-RECIPE.md`](docs/BOOTSTRAP-RECIPE.md): read it before editing `bootstrap/` or the workflows, since a push there starts a build of about 15 hours per architecture.
