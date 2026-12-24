# Open-source Readiness Audit

Last checked on 2026-12-24 for the Rust rewrite (v0.4).

## Result

The source tree was scanned for the PixelLab API key prefix, `sk-` style keys
and private-key markers. No key material was found. The `.secrets` directory is
absent and ignored by Git.

The bundled fonts, artwork and licenses are unchanged from the audited v0.3
tree, but they now live under `assets/` so the Rust build can embed them.

## Fonts

- Heading font: `Noto Serif CJK SC` (`assets/fonts/NotoSerifCJKsc-Regular.otf`)
- Body font: `Noto Sans CJK SC` (`assets/fonts/NotoSansCJKsc-Regular.otf`)
- License: SIL Open Font License 1.1 (`LICENSES/OFL-1.1.txt`)
- Both fonts are compiled into the binary with `include_bytes!`; the UI does
  not load proprietary Windows fonts.

## Content licensing

- Source code: MIT (`LICENSE`).
- Generated pixel artwork and screenshots: CC BY 4.0 (`ASSETS.md`,
  `LICENSES/CC-BY-4.0.txt`).
- Font licenses and third-party crate notices: `THIRD_PARTY_NOTICES.md`.

The artwork is AI-generated through PixelLab. PixelLab's public FAQ says
generated images may be used commercially and asks that users do not train new
models with the generated images.

## Reproducible checks

```powershell
powershell -ExecutionPolicy Bypass -File tools/check-open-source.ps1
cargo test --locked
cargo build --release --locked
```

The GitHub Actions workflow runs the open-source check, the Rust test suite and
a Release build on `windows-latest`.

## Publication history

The original repository history was created only after the v0.3 open-source
audit, from cleaned key-free files. The Rust rewrite (v0.4) was committed on
top of that history; no API-key file has ever been committed.
