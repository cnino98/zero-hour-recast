# Running the checks

From the checkout root, use Python 3.11 or later and the pinned [Rust toolchain](../rust-toolchain.toml). The [CI workflow](../.github/workflows/ci.yml) lists the Linux build dependencies and Windows compiler setup.

```sh
python3 -B tests/run.py
```

The default run needs no game files, display or audio device. It runs formatting, Cargo checks, strict Clippy, ordinary Rust tests, a linked build, Python tests and a separate simulation-scaling measurement. Each run writes a `manifest.json` and per-step logs under `../private/test-results/` by default. Use `--output PATH` to choose a different external directory. The runner honors external `CARGO_HOME` and `CARGO_TARGET_DIR` settings.

GitHub Actions runs these checks on every pull request and push to `main`, across macOS, Linux and Windows on x64 and ARM64. To require passing checks before merging, protect `main`, require pull requests, and select the six platform jobs as required checks.

On POSIX hosts, generated executables and captures are kept for the latest three inactive runs under each result parent. Reuse that parent across retries. Manifests and diagnostic logs are retained. Normal play keeps forty completed session logs, plus protected crash evidence.

The runner checks for empty directories below `crates/*/src` and `crates/*/tests`
before running gates. After moving or removing source files, opt into
`python3 -B tests/run.py --prune-empty-source-dirs` to prune empty directory chains
and continue normal checks. The runner uses bottom-up `rmdir` and preserves source roots, hidden
folders, symlinks, nonempty entries and paths outside those source trees.

## Reference checks

Run `python3 -B tests/run.py --references` to include differential checks against the pinned C++ engine source. To run just those comparisons, use `python3 -B tests/reference/run.py`. Both commands require the external checkout and compilers described in the [reference guide](reference/PROVENANCE.md).

## Optional local validation

Installed scenarios, original-game fixtures and native capture drivers live in a separate, unpublished local harness. Their setup requires owned [game installations and UI fonts](../README.md#build-and-play), the pinned [reference checkout](reference/PROVENANCE.md), and a POSIX desktop with graphics and audio. The local harness documentation supplies its fixture preparation and full-suite commands.

Ordinary builds and all public Cargo features work without that harness. Keep `GENERALS_LOCAL_VALIDATION` unset for public checks; an explicitly configured absolute path enables the local harness. Asset-free regression tests and the existing `simulation_scaling` measurement remain in this checkout and run through the default public runner.

Before packaging, local validation must cover installed startup, menu and shell-flow checks, followed by opening the actual launcher without diagnostic arguments and checking its visible main menu and startup timings. Direct-to-match captures do not cover ordinary launcher startup.

## Bevy upgrades

Keep measured engine contracts unchanged when upgrading Bevy. The ordinary tests exercise actual UI hit testing and image extraction across DPI scales, and verify simulation step counts and clock deltas. The radar extraction regression requires a 70 × 1 physical-pixel strip at DPI 1.0, 1.25 and 2.0; checking the requested node width alone would miss Bevy shrinking its image to 2 × 1.

The local harness also runs `native_ui_gpu_blends_encoded_panels_tints_tiles_and_icons_over_world` on a GPU. It reads back generated pixels without game assets and checks colors, coverage and neighboring pixels; its one-byte tolerance accounts only for GPU UNORM/sRGB rounding. Installed loading-preview and native input/startup checks cover original layouts and real windows. Investigate changed measurements against the original source and the Bevy migration guide before accepting an upgrade; do not simply replace expected values.
