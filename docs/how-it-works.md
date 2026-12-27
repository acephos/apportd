<div align="center">

# How apportd works

[The parts](#the-parts) · [System pages](#the-system-pages) · [Gaming](#gaming) · [Rules](#rules) · [Who may decide](#who-may-decide) · [Notices](#notices) · [Adding a mini-app](#adding-a-mini-app)

</div>

<div align="center">
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="apportd-parts-dark.svg">
  <img src="apportd-parts-light.svg" width="760" alt="The phone keeps one line to apportd, the server, which speaks to everything on the computers">
</picture>
</div>

Machines, Controls and Jobs read and drive `duo`, the tool that shares work between the two computers; the server needs it on its `PATH`. Rules is the face of `rules app`, a program that keeps the rules in git and speaks JSON lines; `APPORTD_RULES` names another one, such as a pretend copy for tests. Gaming is the face of `game app` in the same way (`APPORTD_GAME`).

The first screen asks for the computer's Tailscale address. apportd keeps it, and every mini-app uses it, Doom included; the home grid shows once the computer has answered there, and changing the address in Settings moves them all.

## The parts

| Folder | What it is | Port |
|:---|:---|---:|
| `phone/` | the Android app, in Rust with Rune | |
| `server/` | `apportd-server`, which speaks to the phone and to everything on the computers, in Blood | 7668 |
| `music/` | `apportd-music`, the YouTube Music server, in Blood | 7670 |
| `youtube/` | `apportd-yt`, the video server for both computers, in Blood | 7671 |

`apportd-server` listens on the computer's Tailscale address and on loopback, port 7668. The phone keeps one line to it, over TCP and UDP, that a lost packet doesn't stall (`lane` in the doomscroller repo): `L <look>` switches the wall, and the server answers with the current look and `V <versionCode>` of the APK it serves. `GET /apportd.apk` downloads that APK, from an offset with `Range: bytes=N-`, and `GET /apportd.json` gives its versionCode, size and SHA-256.

The app updates itself with those: `phone/src/update.rs` downloads the APK, carries on after a dropped link and checks it, and `phone/android/Updater.kt` hands it to Android's PackageInstaller. Android wants "Allow from this source" turned on once; from Android 12 on it then usually updates without asking.

## The system pages

The system pages add fixed verbs; anything else is ignored:

| Phone sends | Server does | Server answers |
| --- | --- | --- |
| `W 1` / `W 2` / `W 0` | starts reporting while a page is open, with every reading, or stops | the last `D <json>` at once, then a new one every 2 s (3 s with every reading) while the app is on the screen, or `E <why>` |
| `C <who> <what> <value>` | A change, made at once through an open `duo controls`: who is `omace`, `acephos` or `both`; what is `volume` or `fans` 0-100, `brightness` 1-100, `mute` or `screen` on/off, `laptop-screen` on/off (acephos only), or `media` play-pause/next/previous | `R <who> <what> ok\|no`, for the newest value of a control |
| `X <id>` | `duo stop` on a running or waiting job | `K <id> ok\|no` |
| `G <id>` | `duo log`, without colours, last 80 lines | `O {"id","log"}` |

These run one at a time as programs of their own, while one loop answers the phones, and asks `duo` for state only while some phone watches. There is no verb for power off or sleep, and the only restart is the one for gaming:

## Gaming

| Phone sends | Server answers |
| --- | --- |
| `S`, when it connects | `M <now> {state}`: how gaming stands, with the server's clock in unix seconds, again at every change; `M <now> null` while the program is there but doesn't run; nothing without it |
| `M <id> go\|now\|after\|cancel\|home` | `Y <id> {answer}`. Counts only from the owner's phone or tablet, like a decision about rules, happens once per id, and in the order sent |

The app shows a wish at once and settles on what `game app` says. It never repeats one after a dropped line, and a double tap is one tap: the button that takes the place of another rests first. The names in the state's `walls` are looks as well while gaming lasts; the server passes them to the wall and keeps the normal look for afterwards.

## Rules

Rules has a line of its own. The server keeps one `rules app` running and passes its words on:

| Phone sends | Server answers |
| --- | --- |
| `R <hash>`, or `R -` with nothing kept | `D <hash> [docs]` if the list is another one, else `D <hash>`; `C [changes]`; both again whenever they change; `E <why>` while the program is away |
| `Q <id> {request}` | `A <id> {answer}`. A decision asked again with the same id, after a dropped line, is not made twice |
| `N` | `N [{"id","version","title"}]`: the changes that wait, again at every change |
| `N 2` | the same, and `F [{"id","kind","title","text","at"}]`: what else happened in the last three days, again at every change. `game` is gaming that went wrong, `guard` a notice left as a file in `/var/lib/guard/notices` (`APPORTD_GUARD`) with `"tell":true` in it |

## Who may decide

Everybody on the private network may read. A decision (commit, approve, notes, decline, undo) counts only when `tailscale status` says that its connection comes from an Android or iOS device of the same user, so no program on a computer, and no page in its browser, can answer for the owner. A server that `APPORTD_RULES` gives another program than the real one takes them from anywhere, for tests.

In the app a button that decides rests for 1.5 seconds whenever it begins to mean something else, and each tap meanwhile makes that longer (`phone/src/rules/care.rs`). It sends the version and the go-ahead it was drawn with. Undo stands far from Approve.

Texts are kept on the phone under the name git gives them, so only what changed is fetched. Drafts and notes are written there with every pause in typing.

## Notices

The notices need no push service. `phone/android/Watch.kt` is a foreground service in a small process of its own that holds one connection, says `N 2`, and sleeps until a word comes in. A check about every 15 minutes, a network change and the screen turning on find a dead line. The owner allows notices and running in the background once, from the Rules page. On a locked screen a notice only says that a change waits, or that there is something to look at.

## What the phone shows first

The phone starts with what it showed last and corrects it when the computer answers. A tap shows at once; an older report never undoes it.

## Adding a mini-app

1. Write it as a crate whose screens and handlers use its own state type.
2. Add it to `phone/Cargo.toml` and a field for its state to `Apportd` in `phone/src/lib.rs`.
3. Return that field from `part` and `part_ref` for its type: Rune hands its handlers that part of apportd's state.
4. Give it a button on the home grid in `phone/src/deck.rs` and a `Route`.
