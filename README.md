<div align="center">

# apportd

**A stream deck for your desk, on an Android phone.**

One screen of buttons. Each opens a small app that runs something on your computers.<br>
The server is written in [Blood](https://github.com/anomalyco/blood), the app in Rust with [Rune](https://github.com/anomalyco/rune).

<img src="docs/apportd.webp" width="100%" alt="Four pages of the app: the home screen, Machines, one computer's readings, and the wall for gaming">

</div>

- **Wall** switches the living picture on both monitors, drawn by [wall](https://github.com/acephos/wall).
- **Music** plays from your YouTube Music account out of omace's speaker over Tailscale, with Home mood chips, Explore, full Library (playlists, liked songs, albums, artists, history), autocomplete + scoped search, playlist creation, dislike/like, 295 kbps Music Premium Opus, loudness normalization, gapless playback, editable queue with radio filter chips, synced lyrics (YTM + LRCLIB), lock-screen controls, hardware volume buttons, and `Share → apportd`.
- **YouTube** plays full YouTube videos (up to 4K/1440p/1080p) on either **acephos** or **omace**, live-switchable from the phone with exact timestamp handoff, Home, Subscriptions, Watch Later, History, Playlists, Search + autocomplete, Chapters, Quality, Speed, Captions, SponsorBlock auto-skip, and `Share → apportd`.
- **Doom** is the remote for [Doomscroller](https://github.com/acephos/doomscroller). Share a reel or a post from Instagram or X to apportd and it plays on the monitor.
- **Machines** says first whether something needs you, and what to do about it. Then how busy, how warm and how full each computer is.
- **Controls** sets volume, screens, brightness, fans and media, on one computer or both.
- **Jobs** lists the builds and renders that run, wait or have ended, with their logs and a Stop that asks first.
- **Rules** shows every rule and skill your agents follow. Read them, edit them, and say yes or no to a change as a diff.
- **Gaming** restarts the laptop into Windows, waits for running work if you like, and tells the rest of the desk that you play.

A tap shows at once and settles on what the computer says. One line to the computer carries everything, over TCP and UDP together, so a lost
packet on the Wi-Fi doesn't hold it up. The app updates itself, and its notices need no push service.

## What it costs

Measured on 24 December 2026, size and memory on the 26th, on a Mac mini from 2014:

| The server | |
|:---|---:|
| Memory | 0.5 MB |
| Processor at rest | nothing that can be measured in a minute |
| Size of the program | 156 KB |
| A message, there and back | 0.08 ms |
| A tap on a look, until the wall's program has it | 0.14 ms |

The times are the middle one of many, between programs on the computer itself; your Wi-Fi comes on top. The app is an APK of 22 MB with Doom inside.

## Made with Blood

`apportd-server` is written in **[Blood](https://github.com/anomalyco/blood)**, [Anomaly](https://github.com/anomalyco)'s systems language: one loop, no threads and no unsafe code. The app is drawn by **[Rune](https://github.com/anomalyco/rune)**, Anomaly's interface framework, in
[our fork](https://github.com/acephos/rune/tree/doom) with a few changes for phones. Thank you to the people who make both.

## Setting it up

The phone and the computer have to be in one [Tailscale](https://tailscale.com) network. The server listens there and nowhere else. The first screen asks for the
computer's address; every page uses it from then on.

The phone app finds its neighbours by path, so clone three repos side by side:

```
git clone https://github.com/acephos/apportd
git clone https://github.com/acephos/doomscroller
git clone -b doom https://github.com/acephos/rune rune-doom
```

The doomscroller repo's `deploy/rune.sh` checks Rune out at the commit Doom is built with.

- **Server:** `server/build.sh` tests and builds it with [Blood](https://github.com/anomalyco/blood) (with `duo`: `duo run -m 2 --get server/apportd-server -- server/build.sh`), then run `server/apportd-server`; `server/apportd.service` is a systemd user unit for it. Connections, the line to the phone and the programs it runs are the parts it shares with Doomscroller's server, `lane/blood/` in the doomscroller repo. `APPORTD_BIND` overrides the address it listens on. `server/try.py` tries it in a private network with a made-up `duo`, Tailscale, rules and gaming programs and wall; `server/try.py ./apportd-server bench` times it.
- **Music server:** `music/build.sh` tests and builds `apportd-music` in pure 0-unsafe Blood (`duo run -m 2 --get music/apportd-music -- music/build.sh`), listening on port 7670 (Tailscale + loopback); `music/apportd-music.service` is its systemd user unit, `music/solver.js` is its warm JS decipherer (cached preprocessed player JS), and `music/try.py` runs silent MPRIS, reliability and latency checks.
- **YouTube server:** `youtube/build.sh` tests and builds `apportd-yt` in pure 0-unsafe Blood (`duo run -m 2 --get youtube/apportd-yt -- youtube/build.sh`), listening on port 7671 (Tailscale + loopback) and driving fullscreen `mpv` on `omace` or `acephos`; `youtube/apportd-yt.service` is its systemd user unit and `youtube/try.py` runs silent isolated tests.
- **Phone:** `phone/build.sh` builds the APK, signs it, and puts it where the server serves it. With `duo` installed the Rust library compiles through `duo run` and comes back to `phone/out/`; packaging and signing stay on the computer that has the key. `APPORTD_SERVE=folder` puts the APK somewhere else, for tests. Without `duo` it compiles locally, and `PREBUILT_SO=path` skips the compile.

[How it works](docs/how-it-works.md) has the words the phone and the server exchange, who may decide what, and how to add a mini-app. Machines, Controls, Jobs, Rules and Gaming are faces of
programs of our own that are not published yet; without them those pages stay quiet, and Wall and Doom work.

## License

MIT, see [LICENSE](LICENSE). The app is built with code from other projects that keep their own licenses: [Rune](https://github.com/acephos/rune), and Doom's screens and fonts from [Doomscroller](https://github.com/acephos/doomscroller) (its fonts are under the SIL Open Font License).
