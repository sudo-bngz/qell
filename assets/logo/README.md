# Qell's logo

A `q` lit on an 8×8 LED matrix, with the last dot as a cursor, on a
rounded tile. Three colourways:

- `qell-icon-graphite` — dark grey, white dots. **The app icon**: the
  macOS bundle's `.icns`, the Linux icon, the website and the docs.
- `qell-icon-ember` — warm brown, cream dots.
- `qell-icon-paper` — light, dark dots and a red cursor.

Each comes as an `.svg` and a macOS `.icns`. In Qell, Settings → Appearance
→ App Icon (`app_icon = "graphite" | "ember" | "paper"`) picks the one shown
in the Dock or taskbar while Qell runs.

The PNGs Qell embeds are rendered from the SVGs:

```sh
for v in graphite ember paper; do
  rsvg-convert -w 512 -h 512 assets/logo/qell-icon-$v.svg -o crates/qell-app/assets/icon/$v.png
done
rsvg-convert -w 256 -h 256 assets/logo/qell-icon-graphite.svg -o site/assets/icon-256.png
```
