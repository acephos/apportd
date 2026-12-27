<div align="center">

# apportd

**A stream deck for your desk, on an Android phone.**

One screen of buttons. Each opens a small app that runs something on your computers.<br>
The servers are written in [Blood](https://github.com/anomalyco/blood), the app in Rust with [Rune](https://github.com/anomalyco/rune).

[What is on it](#what-is-on-it) · [How it connects](#how-it-connects) · [What it costs](#what-it-costs) · [Setting it up](#setting-it-up) · [How it works](docs/how-it-works.md)

<img src="docs/apportd.webp" width="320" alt="The app in use: from the home screen into Wall, where a tap changes the look, then to a song and the next one, and to the two computers">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/apportd-stats-dark.svg">
  <img src="docs/apportd-stats-light.svg" width="760" alt="0.5 MB of memory, a program of 157 KB, 0.14 ms from a tap to the wall, no unsafe lines">
</picture>

</div>

## What is on it

<table>
<tr><td><b>Wall</b></td><td>Switches the living picture on both monitors, drawn by <a href="https://github.com/acephos/wall">wall</a>.</td></tr>
<tr><td><b>Music</b></td><td>Your YouTube Music account, out of the computer's speaker: search, library, queue, radio, synced lyrics and lock-screen controls.</td></tr>
<tr><td><b>YouTube</b></td><td>Full videos up to 4K on either computer. Move one to the other screen and it goes on where it was.</td></tr>
<tr><td><b>Doom</b></td><td>The remote for <a href="https://github.com/acephos/doomscroller">Doomscroller</a>. Share a reel or a post to apportd and it plays on the monitor.</td></tr>
<tr><td><b>Machines</b></td><td>Says first whether something needs you, and what to do about it. Then how busy, how warm and how full each computer is.</td></tr>
<tr><td><b>Controls</b></td><td>Volume, screens, brightness, fans and media, on one computer or both.</td></tr>
<tr><td><b>Jobs</b></td><td>The builds and renders that run, wait or have ended, with their logs and a Stop that asks first.</td></tr>
<tr><td><b>Rules</b></td><td>Every rule and skill your agents follow. Read them, edit them, and say yes or no to a change as a diff.</td></tr>
<tr><td><b>Gaming</b></td><td>Restarts the laptop into Windows, waits for running work if you like, and tells the rest of the desk that you play.</td></tr>
</table>

<div align="center">
<img src="docs/pages.webp" width="100%" alt="Four pages: Music, one computer's readings, Controls and Jobs">
</div>

<details>
<summary><b>Everything Music and YouTube can do</b></summary>
<br>

**Music** plays over [Tailscale](https://tailscale.com) with Premium's 295 kbps Opus, even loudness and no gap between songs. Home with its moods, Explore, the full library
(playlists, liked songs, albums, artists, history), search with suggestions, new playlists, likes and dislikes, a queue you can edit with radio
filters, words from YouTube Music and LRCLIB, the phone's volume buttons, and `Share → apportd`.

**YouTube** has Home, Subscriptions, Watch Later, History, Playlists, search with suggestions, chapters, quality, speed, captions,
SponsorBlock, and `Share → apportd`.

</details>

## How it connects

A tap shows at once and settles on what the computer says. One line to the computer carries everything, over TCP and UDP together, so a
lost packet on the Wi-Fi doesn't hold it up. The app updates itself, and its notices need no push service.

<div align="center">
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/apportd-parts-dark.svg">
  <img src="docs/apportd-parts-light.svg" width="760" alt="The phone keeps one line to apportd, the server, which speaks to the wall, Doomscroller, music and video, machines and controls, jobs, rules and gaming">
</picture>
</div>

## What it costs

Three small servers on a Mac mini from 2014, each asleep until something happens:

| | `apportd-server` | `apportd-music` | `apportd-yt` |
|:---|---:|---:|---:|
| Memory at rest | 0.5 MB | 2.9 MB | 2.7 MB |
| Size of the program | 157 KB | 287 KB | 203 KB |
| Ready after | | 3.0 ms | 2.5 ms |

A message goes there and back in **0.08 ms**, and a tap on a look reaches the wall's program in **0.14 ms**. Your Wi-Fi comes on top.

The pages of Music and YouTube arrive as large answers and leave as small ones. Reading them has become 7 to 17 times cheaper since the first version:

<div align="center">
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/apportd-pages-dark.svg">
  <img src="docs/apportd-pages-light.svg" width="760" alt="Milliseconds a page costs the server, first version and now: artist 12.3 and 0.7, playlist 10.7 and 0.8, song history 10.2 and 0.7, song search 5.9 and 0.5, video history 21.7 and 1.9, subscriptions 9.8 and 1.0, video search 10.2 and 1.4">
</picture>
</div>

<sub>Measured from 24 to 27 December 2026; times are the middle one of many, between programs on the computer itself. The app is an APK of 22 MB with Doom inside.</sub>

## Made with Blood and Rune

All three servers are written in **[Blood](https://github.com/anomalyco/blood)**, [Anomaly](https://github.com/anomalyco)'s systems language, without unsafe
code; `apportd-server` is one loop and no threads. The app is drawn by **[Rune](https://github.com/anomalyco/rune)**, Anomaly's interface framework, in
[our fork](https://github.com/acephos/rune/tree/doom) with a few changes for phones. Thank you to the people who make both.

## Setting it up

The phone and the computer have to be in one [Tailscale](https://tailscale.com) network. The servers listen there and on the computer itself, nowhere else. The first screen asks for the
computer's address; every page uses it from then on.

The app finds its neighbours by path, so clone three repos side by side:

```bash
git clone https://github.com/acephos/apportd
git clone https://github.com/acephos/doomscroller
git clone -b doom https://github.com/acephos/rune rune-doom
```

The doomscroller repo's `deploy/rune.sh` checks Rune out at the commit Doom is built with. Then build what you want, each with its tests:

| Part | Build | Runs as | Port |
|:---|:---|:---|---:|
| Server | `server/build.sh` | `server/apportd.service` | 7668 |
| Music | `music/build.sh` | `music/apportd-music.service` | 7670 |
| YouTube | `youtube/build.sh` | `youtube/apportd-yt.service` | 7671 |
| Phone | `phone/build.sh` | an APK, signed and put where the server serves it | |

> [!NOTE]
> Machines, Controls, Jobs, Rules and Gaming are faces of programs of our own that are not published yet. Without them those pages stay quiet, and the others work.

<details>
<summary><b>More about each part</b></summary>
<br>

- **Server.** Connections, the line to the phone and the programs it runs are the parts it shares with Doomscroller's server, `lane/blood/` in the
  doomscroller repo. `APPORTD_BIND` overrides the address it listens on. `server/try.py` tries it in a private network with a made-up `duo`, Tailscale, rules
  and gaming programs and wall; `server/try.py ./apportd-server bench` times it.
- **Music.** `music/solver.js` is its warm decipherer, which keeps YouTube's player ready, and `music/try.py` runs silent checks of players, reliability and latency.
- **YouTube.** It drives `mpv`, full screen on either computer. `youtube/try.py` runs silent tests of its own.
- **Phone.** With `duo` installed the Rust library compiles through `duo run` and comes back to `phone/out/`; packaging and signing stay on the computer that has
  the key. Without `duo` it compiles locally, and `PREBUILT_SO=path` skips the compile. `APPORTD_SERVE=folder` puts the APK somewhere else, for tests.

</details>

[How it works](docs/how-it-works.md) has the words the phone and the server exchange, who may decide what, and how to add a mini-app.

## Its neighbours

- [Wall](https://github.com/acephos/wall) is the living picture it switches.
- [Doomscroller](https://github.com/acephos/doomscroller) is the feed on the tall monitor. Its remote is in here.

## Credits

- [Blood](https://github.com/anomalyco/blood) and [Rune](https://github.com/anomalyco/rune), by Anomaly
- [Rune's fork](https://github.com/acephos/rune), and Doom's screens and fonts from [Doomscroller](https://github.com/acephos/doomscroller), keep their own licenses; the fonts are under the SIL Open Font License
- In the pictures: photos from Unsplash, by way of [Lorem Picsum](https://picsum.photos), for songs that don't exist

[MIT](LICENSE)
