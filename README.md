# apportd

A stream deck for a desk setup, on an Android phone. The home screen is a grid of buttons; each opens a small app that controls something on the computers:

- **Wall** switches the animated wallpaper on both monitors, drawn by [wall](https://github.com/acephos/wall).
- **Doom** is the remote for [Doomscroller](https://github.com/acephos/doomscroller), the fullscreen X and Instagram scroller.

It is one native app built with [Rune](https://github.com/acephos/rune). Each mini-app is its own Rust crate compiled into it: Doom is the `phone` crate of the doomscroller repo, used as it is.

## Layout

```
phone/    the Android app (apportd-phone)
daemon/   apportd-server, which runs on the computer
```

`apportd-server` listens on the computer's Tailscale address and on loopback, port 7668. The phone keeps one connection to it: `L <look>` switches the wall, and the server answers with the current look and `V <versionCode>` of the APK it serves. `GET /apportd.apk` downloads that APK, which is what the app's Update button opens.

## Building

The phone app finds its neighbours by path, so clone three repos side by side:

```
git clone https://github.com/acephos/apportd
git clone https://github.com/acephos/doomscroller
git clone -b doom https://github.com/acephos/rune rune-doom
```

The doomscroller repo's `deploy/rune.sh` checks Rune out at the commit Doom is built with.

- **Server:** `cd daemon && cargo build --release`, then run `target/release/apportd-server` (as a systemd user service, for instance). `APPORTD_BIND` overrides the address it listens on.
- **Phone:** `phone/build.sh` builds the APK, signs it, and puts it where the server serves it. Set `APPORTD_HOST` to the computer's Tailscale address to build it in; without it the app asks on first start.

## Adding a mini-app

1. Write it as a crate whose screens and handlers use its own state type.
2. Add it to `phone/Cargo.toml` and a field for its state to `Apportd` in `phone/src/lib.rs`.
3. Return that field from `part` and `part_ref` for its type: Rune hands its handlers that part of apportd's state.
4. Give it a button on the home grid in `phone/src/deck.rs` and a `Route`.

## License

MIT, see [LICENSE](LICENSE). The app is built with code from other projects that keep their own licenses: [Rune](https://github.com/acephos/rune), and Doom's screens and fonts from [Doomscroller](https://github.com/acephos/doomscroller) (its fonts are under the SIL Open Font License).
