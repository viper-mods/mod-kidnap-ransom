# Changelog

## v0.2.4

- **Fixed: double presses in mod menus.** With several mods installed, one tap of an arrow key,
  Enter, the D-pad or A / Cross could count twice (moving two rows, or selecting and then closing
  the menu). Built on VIper 08494111, which stops the controller copy that older mods needed from
  being read a second time; one updated mod with a menu fixes it for every mod menu.

## v0.2.3

- **New controller chord: View + D-pad down** (hold it, 600 ms) opens the mod menus, instead of L3 + R3, which also is the game's focus mode. Change it with `pad_menu_chord` under `[viper]` in this mod's settings (for example `"L3+R3"` for the old one), and `pad_menu_hold_ms` for the hold time. Every mod uses the same chord. Arrow keys and controller buttons count once in menus. New: `game_language` under `[viper]` runs the game in any of its 13 languages, Japanese included (VIper 3b3fe10f).

## v0.2.2

- **Controller menus work alongside every other mod**: **L3 + R3** opens the newest mod's "VIper Mods" picker even when older mods are installed, and while any mod menu is open the game gets no controller or menu-key input at all (B no longer punches, D-pad up no longer opens the phone) until you let go of the buttons. Native DualSense under every runtime, LARP included (VIper 707533a1).

## v0.2.1

- Menu works with a controller (hold L3+R3 to open; VIper framework aa18256e).

## v0.2.0

- **Fix: captives stay in the car.** A kidnapped NPC no longer jumps out and gets teleported
  back in over and over. They still felt threatened by you (the grab at gunpoint), so as soon as
  you got in or aimed they climbed out, and the mod warped them back every second and a half. Now
  a captive is on your side of things while they ride with you: they sit still in the back while
  you drive, aim or get in and out. Nothing warps them back any more; if one ever does get away,
  they run and you catch them again (5 next to them).
- **Fix: kidnapping is a real grab.** No more NPCs walking willingly into your car from anywhere.
  Draw a gun and press 5 right next to someone (2.5 m): you hold them in front of you. Walk them
  to a car and press 5 (they go in the back and you take the wheel), or just get in yourself.
  With empty hands they pull free and run. When you get out of the car, you take your captive
  with you; get back in and they go in the back again.
- **Fix: a clear way to the ransom.** With the captive in the car, press 5 to call the family: a
  yellow "Ransom Drop" marker appears with GPS, and a big message says how much and how far. 5
  again shows the drop. The menu's first row always says what to do next, and the kidnap row
  changes with it (Grab, Shove into Car, Call for Ransom, Show the Drop).
- **Fix: Backseat Ambush (6) puts you in the back seat.** It used to pick seats the game moves
  you out of (the front passenger seat, the back of a 2-door), so you ended up at the wheel in an
  ordinary carjacking and nothing happened after. Now it needs a 4-door car, takes a real back
  seat and keeps you there. The owner comes back, gets in and drives you to your map waypoint at
  gunpoint (long trips in legs, so far waypoints work; if the owner can't reach the door they get
  in anyway after a while). At the waypoint, 5 takes the driver hostage: they move to the back
  and you get the wheel.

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
