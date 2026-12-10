# Kidnap & Ransom

Kidnap NPCs and collect ransoms in GTA VI.

1. **Grab** (5): draw a gun and press 5 right next to someone. You hold them in front of you.
2. **Shove them in** (5): walk them to a car and press 5 (or just get in: they go in the back).
   They stay seated.
3. **Ransom call** (5): press 5 again. The family names a drop-off point: yellow marker, GPS set.
4. **Drop-off**: drive there with the captive alive in the car. A clean exchange pays the ransom
   plus a bonus (jewelry bag, drug bag, valuables); sometimes it is a double-cross ambush.

Backseat Ambush (6): next to a parked 4-door car, slip into the back seat. The owner comes back
and drives you to your map waypoint at gunpoint; press 5 there to take them hostage.

The menu also holds the captive at a safehouse (the ransom grows while police heat rises), lets
them go for their pocket cash, and switches witness heat and ambush risk.

A [VIper](https://github.com/viper-community/viper) mod for GTA VI. Install it from the mod store
in the VIper launcher.

## Building

```sh
rustup target add x86_64-pc-windows-msvc
cargo build --release --locked
```

The DLL is `target/x86_64-pc-windows-msvc/release/viper_kidnap_ransom.dll`.

## Releasing

Bump `version` in `Cargo.toml`, add a `## v<version>` section to `CHANGELOG.md`, and merge the
change into `main` through a pull request. GitHub Actions builds and attests the DLL, and the
VIper marketplace publishes it after its checks. See
[docs/mod-repos.md](https://github.com/viper-community/viper/blob/main/docs/mod-repos.md).

Don't edit `.github/` or `CODEOWNERS`: they come from the VIper template.

## License

GPL-3.0-or-later. See `LICENSE`.
