# Open-source Readiness Audit

Checked on 2026-11-27.

## Result

The source tree, build output, and `kyoto-focus-LMG-win-x64.zip` package were scanned for the PixelLab API key prefix and private-key markers. No key material was found. The `.secrets` directory is absent and ignored by Git.

## Fonts

The application no longer refers to Windows-only fonts such as Yu Mincho, Yu Gothic, Microsoft YaHei, Segoe UI, or Georgia.

- Heading font: `Noto Serif CJK SC`
- Body font: `Noto Sans CJK SC`
- License: SIL Open Font License 1.1
- Files: `src/KyotoFocusLMG/Assets/Fonts/`
- Full license: `LICENSES/OFL-1.1.txt`

The font files are embedded as WPF resources and can be redistributed with the application.

## Content licensing

- Source code: MIT (`LICENSE`).
- Generated pixel artwork and screenshots: CC BY 4.0 (`ASSETS.md`, `LICENSES/CC-BY-4.0.txt`).
- Font licenses and attribution: `THIRD_PARTY_NOTICES.md`.

The artwork is AI-generated through PixelLab. PixelLab's public FAQ says generated images may be used commercially and asks that users do not train new models with the generated images.

## Reproducible checks

```powershell
powershell -ExecutionPolicy Bypass -File tools/check-open-source.ps1
powershell -ExecutionPolicy Bypass -File tools/check-open-source.ps1 -IncludeBuildOutputs
dotnet build kyoto-focus-LMG.sln -c Release
```

The GitHub Actions workflow runs the source-tree check and a Release build on Windows.

## Publication history

The working tree initially had no Git metadata. The initial repository history is
created only after this audit from the cleaned, key-free files, so there is no
earlier commit containing an API-key file.
