# Icon sources

Every icon here is our own drawing. The PNG, ICNS and ICO files one folder up are generated from these SVGs; edit
the SVG, then regenerate. The contact sheet is `docs/design/redesign-2/app-icon.html`.

| Source | Output | Use |
| --- | --- | --- |
| `app-icon.svg` | `icon.png`, `32x32.png` … `128x128@2x.png`, `icon.icns`, `icon.ico`, `Square*Logo.png`, `StoreLogo.png` | App icon (macOS grid: 824 px body at 100, 100 on a 1024 canvas) |
| `tray-template.svg` | `tray-template.png` (44 px, 22 pt @2x) | Mac menu bar template, black on transparent |
| `tray-light.svg` | `tray-light.png` (32 px) | Other trays with a light theme (dark glyph) |
| `tray-dark.svg` | `tray-dark.png` (32 px) | Other trays with a dark theme (light glyph) |

Regenerate from `apps/desktop/ui`:

```sh
pnpm tauri icon ../src-tauri/icons/source/app-icon.svg -o ../src-tauri/icons
rm -rf ../src-tauri/icons/android ../src-tauri/icons/ios   # mobile sizes are not shipped

# Tray icons: render one size into a scratch folder, then copy it over.
pnpm tauri icon ../src-tauri/icons/source/tray-template.svg -o /tmp/tray -p 44 && cp /tmp/tray/44x44.png ../src-tauri/icons/tray-template.png
pnpm tauri icon ../src-tauri/icons/source/tray-light.svg -o /tmp/tray -p 32 && cp /tmp/tray/32x32.png ../src-tauri/icons/tray-light.png
pnpm tauri icon ../src-tauri/icons/source/tray-dark.svg -o /tmp/tray -p 32 && cp /tmp/tray/32x32.png ../src-tauri/icons/tray-dark.png
```

`src/tray.rs` picks the tray image: the template on the Mac, otherwise the glyph that contrasts with the window
theme, switching when the theme changes.
