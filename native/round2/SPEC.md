# Round two: one page, three toolkits, their own widgets

`turbo-egui`, `turbo-compose`, `turbo-flutter`, each on Linux and Android. Unlike round one there is no shared painter:
every control is the toolkit's own, so text entry, scrolling, focus and menus are part of what is compared.

Looks: **Our glass** and **M3 Expressive**. (The kit's glass is not ported this round.) Colours: `shared/tokens.json`.

A card, at most 440 logical px wide, centred over a moving backdrop, 20 px inside it, top to bottom:
1. Title "Turbo native test".
2. Look switch: "Our glass" | "M3 Expressive" (segmented).
3. "Click me" button, "Clicked N times", "Light"/"Dark" button.
4. "Real glass" | "Clear glass" (disabled in M3 Expressive).
5. Slider labelled "Tint" (0 to 0.9; how much surface colour is in the glass).
6. A row of colour swatches, the palettes of the current mode.
7. Text field "New server name" and an "Add" button. Add or Enter puts the name at the top of the list, selects it, clears the field.
8. A list filling the rest, 1000 rows of 44 px: "Servers", "Backups", "Mods and plugins", "Network", then "Server 5" to "Server 1000".
   Only visible rows are built. Tapping a row selects it.

Menu (right-click, or long-press on touch, anywhere): Next look, Next colour, Light / dark, Clear / real glass, Reset, Quit.
Keys: Esc closes the menu; 1 and 2 switch looks when the text field is not focused.

Backdrop: background colour, three slowly drifting soft blobs in the accent family, faint diagonal stripes.
Our glass: what is behind the card is blurred (14 px), saturation 1.7, bent at the rim; surface colour fill 0.34 dark, 0.46 light
(clear glass: blur 2, fill 0.05); corner radius 24; a thin bright rim.
