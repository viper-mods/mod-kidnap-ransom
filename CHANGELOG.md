# Changelog

## v0.1.2

- **Fix: no more crash when the menu opens.** The previous release was built on a VIper menu change (text that shrinks to fit) that made the game crash with a "device removed" error whenever this mod's menu opened. The menu is back to the VIper 0.2.24 one; your keys and settings are kept (VIper 8711262f).

## v0.1.1

- Built on VIper framework 9d713180: menu text that is too long now shrinks, then ends in "…".
- New default keys, plain digit-row keys: Threaten & Kidnap **5** (was Alt+T), Backseat Ambush
  **6** (was Alt+B). Keyboard and Mouse Settings uses Alt to switch shoulders, so the old chords
  also did that. Keys still on the old defaults (which earlier versions wrote into the settings
  file) move once, in the same game; keys you set yourself stay. The menu and the backseat hint
  show the keys you actually have.

## v0.1.0

- Repository created from the VIper monorepo (`mods/examples/kidnap-ransom`). Same behaviour as the
  store's v0.1.0.
