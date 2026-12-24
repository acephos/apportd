# apportd

A stream deck for a desk setup, on an Android phone. The home screen is a grid of buttons; each opens a small app that controls something on the computers:

- **Wall** switches the animated wallpaper on both monitors, drawn by [wall](https://github.com/acephos/wall).
- **Doom** is the remote for [Doomscroller](https://github.com/acephos/doomscroller), the fullscreen X and Instagram scroller. Share a reel or a post from the Instagram or X app to apportd and it plays on the monitor.
- **Machines** says first whether something needs the owner, with what is wrong and what to do; what an agent is already looking into is one calm line. Then both computers at a glance: how busy, how warm, how full, and what they are doing. A computer opens to its readings by the question they answer (how busy, how warm, how full, how well connected), each with the answer in its line, the few that matter inside, and the rest behind More. `duo` names and judges the readings, so new ones appear without an app update.
- **Controls** sets volume, mute, screen, laptop brightness, fans and media on one computer or both. A change shows at once and is corrected by the next report.
- **Jobs** lists the builds and renders running, waiting and lately ended on each computer, with the end of each log and a Stop that asks first.
- **Rules** says first whether a change waits for the owner's yes, and what would be different in one sentence. Below is every rule and skill the agents on both computers follow, by what it is for: read them, search them, edit them and commit, and review a change as a diff, with notes on lines. A notice says when a change waits, also with the app closed.
- **Gaming** restarts the laptop into Windows to play. With work running there it asks first: after that, or now. It can be cancelled until the restart itself. While the owner plays, Machines says so instead of calling the laptop away, the Wall page offers the walls for gaming, and both turn back when it is up again.

Machines, Controls and Jobs read and drive `duo`, the tool that shares work between the two computers; the server needs it on its `PATH`. Rules is the face of `rules app`, a program that keeps the rules in git and speaks JSON lines; `APPORTD_RULES` names another one, such as a pretend copy for tests. Gaming is the face of `game app` in the same way (`APPORTD_GAME`).

The first screen asks for the computer's Tailscale address. apportd keeps it, and every mini-app uses it, Doom included; the home grid shows once the computer has answered there, and changing the address in Settings moves them all.

It is one native app built with [Rune](https://github.com/acephos/rune). Each mini-app is its own Rust crate compiled into it: Doom is the `phone` crate of the doomscroller repo, used as it is.

## Layout

```
phone/    the Android app (apportd-phone)
server/   apportd-server, which runs on the computer, in Blood
```

`apportd-server` listens on the computer's Tailscale address and on loopback, port 7668. The phone keeps one line to it, over TCP and UDP, that a lost packet doesn't stall (`lane` in the doomscroller repo): `L <look>` switches the wall, and the server answers with the current look and `V <versionCode>` of the APK it serves. `GET /apportd.apk` downloads that APK, from an offset with `Range: bytes=N-`, and `GET /apportd.json` gives its versionCode, size and SHA-256.

The app updates itself with those: `phone/src/update.rs` downloads the APK, carries on after a dropped link and checks it, and `phone/android/Updater.kt` hands it to Android's PackageInstaller. Android wants "Allow from this source" turned on once; from Android 12 on it then usually updates without asking.

The system pages add fixed verbs; anything else is ignored:

| Phone sends | Server does | Server answers |
| --- | --- | --- |
| `W 1` / `W 2` / `W 0` | starts reporting while a page is open, with every reading, or stops | the last `D <json>` at once, then a new one every 2 s (3 s with every reading) while the app is on the screen, or `E <why>` |
| `C <who> <what> <value>` | A change, made at once through an open `duo controls`: who is `omace`, `acephos` or `both`; what is `volume` or `fans` 0-100, `brightness` 1-100, `mute` or `screen` on/off, `laptop-screen` on/off (acephos only), or `media` play-pause/next/previous | `R <who> <what> ok\|no`, for the newest value of a control |
| `X <id>` | `duo stop` on a running or waiting job | `K <id> ok\|no` |
| `G <id>` | `duo log`, without colours, last 80 lines | `O {"id","log"}` |

These run one at a time as programs of their own, while one loop answers the phones, and asks `duo` for state only while some phone watches. There is no verb for power off or sleep, and the only restart is the one for gaming:

| Phone sends | Server answers |
| --- | --- |
| `S`, when it connects | `M <now> {state}`: how gaming stands, with the server's clock in unix seconds, again at every change; `M <now> null` while the program is there but doesn't run; nothing without it |
| `M <id> go\|now\|after\|cancel\|home` | `Y <id> {answer}`. Counts only from the owner's phone or tablet, like a decision about rules, happens once per id, and in the order sent |

The app shows a wish at once and settles on what `game app` says. It never repeats one after a dropped line, and a double tap is one tap: the button that takes the place of another rests first. The names in the state's `walls` are looks as well while gaming lasts; the server passes them to the wall and keeps the normal look for afterwards.

Rules has a line of its own. The server keeps one `rules app` running and passes its words on:

| Phone sends | Server answers |
| --- | --- |
| `R <hash>`, or `R -` with nothing kept | `D <hash> [docs]` if the list is another one, else `D <hash>`; `C [changes]`; both again whenever they change; `E <why>` while the program is away |
| `Q <id> {request}` | `A <id> {answer}`. A decision asked again with the same id, after a dropped line, is not made twice |
| `N` | `N [{"id","version","title"}]`: the changes that wait, again at every change |
| `N 2` | the same, and `F [{"id","kind","title","text","at"}]`: what else happened in the last three days, again at every change. `game` is gaming that went wrong, `guard` a notice left as a file in `/var/lib/guard/notices` (`APPORTD_GUARD`) with `"tell":true` in it |

Everybody on the private network may read. A decision (commit, approve, notes, decline, undo) counts only when `tailscale status` says that its connection comes from an Android or iOS device of the same user, so no program on a computer, and no page in its browser, can answer for the owner. A server that `APPORTD_RULES` gives another program than the real one takes them from anywhere, for tests.

In the app a button that decides rests for 1.5 seconds whenever it begins to mean something else, and each tap meanwhile makes that longer (`phone/src/rules/care.rs`). It sends the version and the go-ahead it was drawn with. Undo stands far from Approve.

Texts are kept on the phone under the name git gives them, so only what changed is fetched. Drafts and notes are written there with every pause in typing.

The notices need no push service. `phone/android/Watch.kt` is a foreground service in a small process of its own that holds one connection, says `N 2`, and sleeps until a word comes in. A check about every 15 minutes, a network change and the screen turning on find a dead line. The owner allows notices and running in the background once, from the Rules page. On a locked screen a notice only says that a change waits, or that there is something to look at.

The phone starts with what it showed last and corrects it when the computer answers. A tap shows at once; an older report never undoes it.

## Building

The phone app finds its neighbours by path, so clone three repos side by side:

```
git clone https://github.com/acephos/apportd
git clone https://github.com/acephos/doomscroller
git clone -b doom https://github.com/acephos/rune rune-doom
```

The doomscroller repo's `deploy/rune.sh` checks Rune out at the commit Doom is built with.

- **Server:** `server/build.sh` tests and builds it with [Blood](https://github.com/anomalyco/blood) (with `duo`: `duo run -m 2 --get server/apportd-server -- server/build.sh`), then run `server/apportd-server`; `server/apportd.service` is a systemd user unit for it. Connections, the line to the phone and the programs it runs are the parts it shares with Doomscroller's server, `lane/blood/` in the doomscroller repo. `APPORTD_BIND` overrides the address it listens on. `server/try.py` tries it in a private network with a made-up `duo`, Tailscale, rules and gaming programs and wall; `server/try.py ./apportd-server bench` times it.
- **Phone:** `phone/build.sh` builds the APK, signs it, and puts it where the server serves it. With `duo` installed the Rust library compiles through `duo run` and comes back to `phone/out/`; packaging and signing stay on the computer that has the key. `APPORTD_SERVE=folder` puts the APK somewhere else, for tests. Without `duo` it compiles locally, and `PREBUILT_SO=path` skips the compile.

## Adding a mini-app

1. Write it as a crate whose screens and handlers use its own state type.
2. Add it to `phone/Cargo.toml` and a field for its state to `Apportd` in `phone/src/lib.rs`.
3. Return that field from `part` and `part_ref` for its type: Rune hands its handlers that part of apportd's state.
4. Give it a button on the home grid in `phone/src/deck.rs` and a `Route`.

## License

MIT, see [LICENSE](LICENSE). The app is built with code from other projects that keep their own licenses: [Rune](https://github.com/acephos/rune), and Doom's screens and fonts from [Doomscroller](https://github.com/acephos/doomscroller) (its fonts are under the SIL Open Font License).
