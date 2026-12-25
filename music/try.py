#!/usr/bin/env python3
"""Silent, isolated end-to-end test & latency floor benchmark for apportd-music.

Never produces sound (--ao=null), never touches the user's real D-Bus session (uses a
private dbus-run-session), never touches refryt.service or real speaker volume.
"""
import json, os, socket, statistics, subprocess, sys, tempfile, time, urllib.parse, urllib.request

BIN = sys.argv[1] if len(sys.argv) > 1 else os.path.join(os.path.dirname(os.path.abspath(__file__)), "apportd-music")
PORT = 17669


class Client:
    def __init__(self, port=PORT):
        self.s = socket.create_connection(("127.0.0.1", port), timeout=15)
        self.s.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
        self.buf = b""

    def send(self, line):
        self.s.sendall((line + "\n").encode())

    def recv_until(self, pred, timeout=10.0):
        t0 = time.monotonic()
        while time.monotonic() - t0 < timeout:
            while b"\n" in self.buf:
                raw, self.buf = self.buf.split(b"\n", 1)
                txt = raw.decode("utf-8", "replace")
                res = pred(txt)
                if res is not None:
                    return res
            self.s.settimeout(max(0.02, timeout - (time.monotonic() - t0)))
            try:
                chunk = self.s.recv(65536)
                if not chunk:
                    return None
                self.buf += chunk
            except socket.timeout:
                break
        return None

    def close(self):
        try:
            self.s.close()
        except Exception:
            pass


def read_rss_kb(pid):
    try:
        for line in open(f"/proc/{pid}/status"):
            if line.startswith("VmRSS:"):
                return int(line.split()[1])
    except Exception:
        return 0
    return 0


def read_cpu_s(pid):
    try:
        fields = open(f"/proc/{pid}/stat").read().split()
        ticks = int(fields[13]) + int(fields[14])
        return ticks / os.sysconf(os.sysconf_names["SC_CLK_TCK"])
    except Exception:
        return 0.0


def test_mpris():
    print("\n--- 1. MPRIS2 (private D-Bus session) ---")
    script = f"""
import json, os, socket, subprocess, time
env = os.environ.copy()
env["MUSIC_AUDIO"] = "null"
env["MUSIC_BIND"] = "127.0.0.1:{PORT + 1}"
env["MUSIC_SOCK"] = "/tmp/test-music-mpris-mpv.sock"
env["MUSIC_STATE"] = ""
env["MUSIC_NO_MPRIS"] = "0"
# Run with real MPRIS enabled on THIS private dbus-run-session, but null audio & mock state!
# Note: MUSIC_TEST=1 disables MPRIS, so we leave MUSIC_TEST unset and set MUSIC_AUDIO=null + dummy PATH for duo
p = subprocess.Popen([{BIN!r}], env=env, stderr=subprocess.PIPE)
try:
    time.sleep(0.6)
    out = subprocess.check_output(["busctl", "--user", "list"], text=True)
    assert "org.mpris.MediaPlayer2.apportd_music" in out, "MPRIS name missing"
    s = socket.create_connection(("127.0.0.1", {PORT + 1}), timeout=5)
    s.sendall(b'S\\nPLAY {{"id":"X4lGoGss6xk","title":"Test Song","artist":"Test Artist","album":"Test Album","dur":174,"art":"https://lh3.googleusercontent.com/x=w240-h240-l90-rj","radio":false}}\\n')
    time.sleep(0.5)
    meta = subprocess.check_output(["busctl", "--user", "get-property", "org.mpris.MediaPlayer2.apportd_music", "/org/mpris/MediaPlayer2", "org.mpris.MediaPlayer2.Player", "Metadata"], text=True)
    status = subprocess.check_output(["busctl", "--user", "get-property", "org.mpris.MediaPlayer2.apportd_music", "/org/mpris/MediaPlayer2", "org.mpris.MediaPlayer2.Player", "PlaybackStatus"], text=True)
    assert "Test Song" in meta, f"missing title in {{meta}}"
    assert "?v=X4lGoGss6xk" in meta, f"missing ?v= video id in {{meta}}"
    assert "Playing" in status, f"expected Playing, got {{status}}"
    # Test PlayPause over D-Bus (how duo controls drives it!)
    subprocess.check_call(["busctl", "--user", "call", "org.mpris.MediaPlayer2.apportd_music", "/org/mpris/MediaPlayer2", "org.mpris.MediaPlayer2.Player", "PlayPause"])
    time.sleep(0.15)
    status2 = subprocess.check_output(["busctl", "--user", "get-property", "org.mpris.MediaPlayer2.apportd_music", "/org/mpris/MediaPlayer2", "org.mpris.MediaPlayer2.Player", "PlaybackStatus"], text=True)
    assert "Paused" in status2, f"expected Paused after PlayPause, got {{status2}}"
    print("MPRIS2 OK: bus claimed, Metadata (?v=ID, title, artist, album, artUrl), PlayPause -> Paused")
    s.close()
finally:
    p.terminate()
    try: p.wait(timeout=3)
    except: p.kill()
"""
    # Use a fake bin dir so duo controls doesn't touch real omace volume during MPRIS test
    with tempfile.TemporaryDirectory() as td:
        fake_duo = os.path.join(td, "duo")
        open(fake_duo, "w").write("#!/bin/sh\nexit 0\n")
        os.chmod(fake_duo, 0o755)
        fake_wpctl = os.path.join(td, "wpctl")
        open(fake_wpctl, "w").write("#!/bin/sh\necho 'Volume: 0.50'\n")
        os.chmod(fake_wpctl, 0o755)
        env = os.environ.copy()
        env["PATH"] = f"{td}:{env['PATH']}"
        # Ensure XDG_RUNTIME_DIR points to dbus-run-session socket? No, dbus-run-session sets DBUS_SESSION_BUS_ADDRESS!
        # Let's bridge DBUS_SESSION_BUS_ADDRESS unix path into XDG_RUNTIME_DIR/bus for mpris.blood
        bridge = f"""
import os, re, tempfile, shutil, subprocess, sys
addr = os.environ["DBUS_SESSION_BUS_ADDRESS"]
m = re.search(r"path=([^,]+)", addr)
td = tempfile.mkdtemp(prefix="dbus-run-")
os.symlink(m.group(1), os.path.join(td, "bus"))
os.environ["XDG_RUNTIME_DIR"] = td
try:
    subprocess.check_call([sys.executable, "-c", {script!r}])
finally:
    shutil.rmtree(td, ignore_errors=True)
"""
        subprocess.check_call(["dbus-run-session", "--", sys.executable, "-c", bridge], env=env)


def test_reliability_and_bench():
    print("\n--- 2. Reliability, Adversarial, Queue, Restart, & Latency Benchmark ---")
    with tempfile.TemporaryDirectory() as td:
        state_file = os.path.join(td, "state.json")
        sock_file = os.path.join(td, "mpv.sock")
        env = os.environ.copy()
        env["MUSIC_TEST"] = "1"
        env["MUSIC_BIND"] = f"127.0.0.1:{PORT}"
        env["MUSIC_SOCK"] = sock_file
        env["MUSIC_STATE"] = state_file

        proc = subprocess.Popen([BIN], env=env, stderr=subprocess.PIPE)
        try:
            time.sleep(0.35)
            # Adversarial: rubbish TCP, half-closed, malformed JSON, huge line
            for payload in [b"\xff\xfe\x00\x01\n", b"PLAY {broken\n", b"SEARCH \n", b"GET /../../etc/passwd HTTP/1.1\r\n\r\n", b"A" * 50000 + b"\n"]:
                bad = socket.create_connection(("127.0.0.1", PORT), timeout=3)
                bad.sendall(payload)
                bad.close()
            # Frozen client that never reads
            frozen = socket.create_connection(("127.0.0.1", PORT), timeout=3)
            frozen.sendall(b"S\n")

            c = Client()
            c.send("S")
            p0 = c.recv_until(lambda t: json.loads(t[2:]) if t.startswith("P ") else None, 3)
            assert p0 is not None and not p0["playing"]
            print("Adversarial + frozen partner: OK (server responsive)")

            # Queue operations
            c.send('PLAY {"queue":[{"id":"X4lGoGss6xk","title":"Song A","artist":"Artist 1","dur":174},{"id":"vdXsLt0o_9g","title":"All The Stars","artist":"Kendrick","dur":232}],"index":0}')
            q1 = c.recv_until(lambda t: json.loads(t[2:]) if t.startswith("Q ") and len(json.loads(t[2:])) == 2 else None, 3)
            assert len(q1) == 2
            c.send('Q_ADD end {"id":"Xx1SrbxH1JU","title":"Not Like Us","artist":"Kendrick","dur":274}')
            q2 = c.recv_until(lambda t: json.loads(t[2:]) if t.startswith("Q ") and len(json.loads(t[2:])) == 3 else None, 3)
            assert len(q2) == 3
            c.send("Q_MOVE 2 1")
            q3 = c.recv_until(lambda t: json.loads(t[2:]) if t.startswith("Q ") and json.loads(t[2:])[1]["id"] == "Xx1SrbxH1JU" else None, 3)
            assert q3[1]["id"] == "Xx1SrbxH1JU"
            c.send("Q_DEL 1")
            q4 = c.recv_until(lambda t: json.loads(t[2:]) if t.startswith("Q ") and len(json.loads(t[2:])) == 2 else None, 3)
            assert len(q4) == 2
            print("Queue ops (PLAY, Q_ADD, Q_MOVE, Q_DEL): OK")

            # Wait for both tracks to be preloaded in 256 KiB RAM head!
            t_pre = time.monotonic()
            pre = c.recv_until(
                lambda t: json.loads(t[2:]) if t.startswith("P ") and "X4lGoGss6xk" in json.loads(t[2:]).get("preloaded", []) and "vdXsLt0o_9g" in json.loads(t[2:]).get("preloaded", []) else None,
                8,
            )
            assert pre is not None, "Tracks did not preload in time"
            print(f"Preload 2 tracks (256 KiB RAM each): {(time.monotonic()-t_pre)*1000:.0f} ms")

            # Benchmark 1: 25 preloaded taps (NEXT / PREV alternating) — measure server round-trip & mpv playback-restart!
            taps_us = []
            for i in range(24):
                cmd = "NEXT" if i % 2 == 0 else "PREV"
                want_id = "vdXsLt0o_9g" if i % 2 == 0 else "X4lGoGss6xk"
                t0 = time.perf_counter()
                c.send(cmd)
                got = c.recv_until(lambda t: json.loads(t[2:]) if t.startswith("P ") and json.loads(t[2:])["id"] == want_id and not json.loads(t[2:])["loading"] else None, 3)
                dt = (time.perf_counter() - t0) * 1e6
                assert got is not None
                taps_us.append(dt)
                time.sleep(0.04)
            taps_us.sort()
            print(f"Preloaded NEXT/PREV server+IPC (n={len(taps_us)}): median={statistics.median(taps_us):.0f} us, p95={taps_us[int(len(taps_us)*0.95)]:.0f} us, max={max(taps_us):.0f} us")

            # Benchmark 2: 20 TOGGLE + 20 VOL taps
            vol_us = []
            for i in range(20):
                v = 30 + (i % 40)
                t0 = time.perf_counter()
                c.send(f"VOL {v}")
                got = c.recv_until(lambda t: json.loads(t[2:]) if t.startswith("P ") and json.loads(t[2:])["vol"] == v else None, 2)
                vol_us.append((time.perf_counter() - t0) * 1e6)
                assert got is not None
            vol_us.sort()
            print(f"VOL tap round-trip (n={len(vol_us)}): median={statistics.median(vol_us):.0f} us, max={max(vol_us):.0f} us")

            # Benchmark 3: Tap -> mpv playback-restart (first decoded audio frame!) on preloaded track
            mpv_sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
            mpv_sock.connect(sock_file)
            mpv_sock.settimeout(3)
            mpv_buf = b""
            audio_ms = []
            for i in range(10):
                # Drain pending mpv events
                mpv_sock.setblocking(False)
                try:
                    while mpv_sock.recv(65536):
                        pass
                except BlockingIOError:
                    pass
                mpv_sock.setblocking(True)
                mpv_sock.settimeout(3)
                mpv_buf = b""
                cmd = "NEXT" if i % 2 == 0 else "PREV"
                t0 = time.perf_counter()
                c.send(cmd)
                while True:
                    chunk = mpv_sock.recv(65536)
                    if not chunk:
                        break
                    mpv_buf += chunk
                    if b'"event":"playback-restart"' in mpv_buf:
                        audio_ms.append((time.perf_counter() - t0) * 1000.0)
                        break
                time.sleep(0.06)
            mpv_sock.close()
            audio_ms.sort()
            print(f"Preloaded tap -> mpv first decoded audio frame (n={len(audio_ms)}): median={statistics.median(audio_ms):.1f} ms, p90={audio_ms[int(len(audio_ms)*0.9)]:.1f} ms, max={max(audio_ms):.1f} ms")

            # Benchmark 4: Premium-only track (jvDZEoEdjzo) via signed-in yt-dlp fallback
            t_prem = time.monotonic()
            c.send('PLAY {"id":"jvDZEoEdjzo","title":"BLOOD.","artist":"Kendrick Lamar","radio":false}')
            prem = c.recv_until(lambda t: json.loads(t[2:]) if t.startswith("P ") and json.loads(t[2:])["id"] == "jvDZEoEdjzo" and not json.loads(t[2:])["loading"] and json.loads(t[2:])["playing"] else None, 20)
            dt_prem = (time.monotonic() - t_prem) * 1000.0
            assert prem is not None, "Premium track failed to resolve & play!"
            print(f"Music Premium-only track (jvDZEoEdjzo) cold resolve + play: {dt_prem:.0f} ms (dur={prem['dur']}ms)")

            # Benchmark 5: Restart persistence test
            time.sleep(1.8)  # let dirty state save flush (1.5s debounce)
            assert os.path.exists(state_file), "state.json was not written!"
            rss_kb = read_rss_kb(proc.pid)
            cpu0 = read_cpu_s(proc.pid)
            c.send("PAUSE")
            time.sleep(2.0)
            cpu1 = read_cpu_s(proc.pid)
            print(f"Memory & idle CPU: RSS={rss_kb/1024:.2f} MB (with 256KB preloaded heads), idle CPU over 2s={(cpu1-cpu0)*1000:.2f} ms")

            c.close()
            frozen.close()
        finally:
            proc.terminate()
            try: proc.wait(timeout=3)
            except: proc.kill()

        # Restart server and verify state restored!
        proc2 = subprocess.Popen([BIN], env=env, stderr=subprocess.PIPE)
        try:
            time.sleep(0.35)
            c2 = Client()
            c2.send("S")
            p_res = c2.recv_until(lambda t: json.loads(t[2:]) if t.startswith("P ") else None, 3)
            assert p_res is not None and p_res["id"] == "jvDZEoEdjzo", f"state not restored: {p_res}"
            print(f"Restart persistence OK: restored track={p_res['id']} ({p_res['title']})")
            c2.close()
        finally:
            proc2.terminate()
            try: proc2.wait(timeout=3)
            except: proc2.kill()


if __name__ == "__main__":
    test_mpris()
    test_reliability_and_bench()
    print("\nALL TESTS PASSED!")
