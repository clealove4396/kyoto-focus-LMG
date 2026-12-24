# Third-Party Notices

## Noto CJK fonts

- `Noto Sans CJK SC`
- `Noto Serif CJK SC`

Copyright:

- Noto Sans CJK SC: © 2014-2021 Adobe (http://www.adobe.com/).
- Noto Serif CJK SC: © 2017-2024 Adobe (http://www.adobe.com/).

License: SIL Open Font License, Version 1.1.

Source: <https://github.com/notofonts/noto-cjk>

The complete license text is in `LICENSES/OFL-1.1.txt`. The font files are
bundled with the application and are not covered by the MIT source-code
license.

## PixelLab-generated artwork

The pixel-art trees, growth stages, crests, and UI backdrops were generated
with PixelLab using prompts stored in this repository. PixelLab's FAQ says that
generated images may be used commercially and asks that users do not train new
models on generated images.

Source: <https://www.pixellab.ai/docs/faq>

Project artwork licensing is described in `ASSETS.md`.

## Rust crates

Version 0.4 of the application is written in Rust. It links the following
open-source crates (see `Cargo.lock` for exact versions):

- `eframe` / `egui` — MIT OR Apache-2.0 (windowing, UI and OpenGL rendering)
- `tray-icon` / `muda` — MIT OR Apache-2.0 (system tray icon and menu)
- `serde` / `serde_json` — MIT OR Apache-2.0 (local JSON persistence)
- `chrono` — MIT OR Apache-2.0 (local timestamps)
- `uuid` — Apache-2.0 OR MIT
- `image` — MIT OR Apache-2.0 (PNG decoding)
- `include_dir` — MIT (embedding artwork and data into the binary)
- `tauri-winrt-notification` — MIT OR Apache-2.0 (Windows toast notifications for tray balloons)

The original .NET 8 / WPF implementation (v0.3 and earlier) used the MIT-licensed
.NET runtime; it was replaced by the Rust rewrite in v0.4 and remains available
in Git history.
