#!/usr/bin/env python3
"""Silent isolated integration & latency benchmark suite for apportd-yt."""
import json
import os
import socket
import statistics
import subprocess
import sys
import tempfile
import time
import urllib.parse
import urllib.request

ROOT = os.path.dirname(os.path.realpath(__file__))
BIN = os.path.join(ROOT, "apportd-yt")
SOLVER = os.path.join(os.path.dirname(ROOT), "music", "solver.js")


def read_pss_kb(pid):
    try:
        with open(f"/proc/{pid}/smaps_rollup") as f:
            for line in f:
                if line.startswith("Pss:"):
                    return int(line.split()[1])
    except Exception:
        pass
    return 0


def read_cpu_ms(pid):
    try:
        with open(f"/proc/{pid}/stat") as f:
            parts = f.read().split(")")[1].split()
            ticks = int(parts[11]) + int(parts[12])
            return ticks * 1000.0 / os.sysconf("SC_CLK_TCK")
    except Exception:
        return 0.0


def main():
    port = 17681
    with tempfile.TemporaryDirectory() as td:
        sock_path = os.path.join(td, "mpv.sock")
        env = os.environ.copy()
        env.update({
            "YT_TEST": "1",
            "YT_BIND": f"127.0.0.1:{port}",
            "YT_SOCK": sock_path,
            "YT_SOLVER": SOLVER,
        })
        proc = subprocess.Popen([BIN], env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        try:
            ready = False
            for _ in range(50):
                time.sleep(0.05)
                try:
                    with urllib.request.urlopen(f"http://127.0.0.1:{port}/health", timeout=1) as r:
                        h = json.loads(r.read().decode())
                        if h.get("ok"):
                            ready = True
                            break
                except Exception:
                    pass
            assert ready, "apportd-yt did not become ready"
            pss_idle = read_pss_kb(proc.pid)

            # Adversarial rubbish + frozen client must not block good clients
            bad = socket.create_connection(("127.0.0.1", port), timeout=3)
            bad.sendall(b"\xff\xfe\x00JUNK_NO_NEWLINE")
            frozen = socket.create_connection(("127.0.0.1", port), timeout=3)
            frozen.sendall(b"S\n")

            s = socket.create_connection(("127.0.0.1", port), timeout=5)
            s.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
            f = s.makefile("rwb", buffering=0)

            def send(cmd):
                f.write((cmd + "\n").encode())

            buf = bytearray()

            def recv_until(pred, timeout=10.0):
                nonlocal buf
                t_end = time.monotonic() + timeout
                while time.monotonic() < t_end:
                    while b"\n" in buf:
                        idx = buf.index(b"\n")
                        line = bytes(buf[:idx]).decode("utf-8", "replace")
                        del buf[: idx + 1]
                        if pred(line):
                            return line
                    s.settimeout(max(0.05, t_end - time.monotonic()))
                    try:
                        chunk = s.recv(65536)
                        if not chunk:
                            return None
                        buf.extend(chunk)
                    except socket.timeout:
                        pass
                return None

            # Ping latency floor
            rtts = []
            for _ in range(25):
                t0 = time.perf_counter()
                send("P")
                assert recv_until(lambda l: l == "P", 2.0) == "P"
                rtts.append((time.perf_counter() - t0) * 1000.0)
            print(f"[PASS] TCP ping floor: median={statistics.median(rtts):.3f} ms, p90={sorted(rtts)[22]:.3f} ms")

            send("S")
            h = recv_until(lambda l: l.startswith("H "), 10.0)
            assert h is not None and len(json.loads(h[2:])) > 0
            print(f"[PASS] Home feed: {len(json.loads(h[2:]))} videos")

            send("SUBS")
            sb = recv_until(lambda l: l.startswith("SUBS "), 10.0)
            assert sb is not None and len(json.loads(sb[5:])) > 0
            print(f"[PASS] Subscriptions: {len(json.loads(sb[5:]))} videos")

            send("LIB l1 history")
            lh = recv_until(lambda l: l.startswith("A l1 "), 10.0)
            assert lh is not None and len(json.loads(lh.split(" ", 2)[2])["items"]) > 0
            print(f"[PASS] History: {len(json.loads(lh.split(' ', 2)[2])['items'])} videos")

            send("SUGGEST g1 fireship")
            sg = recv_until(lambda l: l.startswith("A g1 "), 6.0)
            assert sg is not None and len(json.loads(sg.split(" ", 2)[2])["suggestions"]) > 0
            print("[PASS] Autocomplete suggestions")

            send("SEARCH s1 rust lang")
            sr = recv_until(lambda l: l.startswith("A s1 "), 10.0)
            assert sr is not None and len(json.loads(sr.split(" ", 2)[2])["items"]) > 0
            print("[PASS] Search")

            # Play the exact non-music video that failed before ("It finally happened...") & verify JPEG thumb!
            t0 = time.perf_counter()
            send("PLAY 4I3xRJ5xwtA")
            st = recv_until(lambda l: l.startswith("P ") and '"loading":false' in l and '"active":true' in l, 10.0)
            dt_play = (time.perf_counter() - t0) * 1000.0
            assert st is not None
            pj = json.loads(st[2:])
            assert pj["height"] >= 720 and pj["err"] == "", f"Play failed: {pj}"
            print(f"[PASS] Non-music video 4I3xRJ5xwtA cold resolve ({pj['height']}p MP4 + AAC + {len(pj['captions'])} CC): {dt_play:.1f} ms")

            tu = f"http://127.0.0.1:{port}/thumb?u=" + urllib.parse.quote("https://i.ytimg.com/vi_webp/4I3xRJ5xwtA/hq720.webp", safe="")
            with urllib.request.urlopen(tu, timeout=5) as r:
                tb = r.read()
                assert r.status == 200 and tb[:2] == b"\xff\xd8", f"Expected JPEG thumb, got {tb[:8]}"
            print(f"[PASS] /thumb WebP->JPEG normalization OK ({len(tb)} bytes JPEG)")

            # Display switch, quality, speed, caption, sponsorblock, volume, close
            send("DISPLAY omace")
            assert recv_until(lambda l: l.startswith("P ") and '"display":"omace"' in l, 3.0)
            send("SPEED 150")
            assert recv_until(lambda l: l.startswith("P ") and '"speed":150' in l, 3.0)
            if len(pj["captions"]) > 0:
                send("CAPTION 0")
                assert recv_until(lambda l: l.startswith("P ") and '"caption":0' in l, 3.0)
            send("SPONSORBLOCK off")
            assert recv_until(lambda l: l.startswith("P ") and '"sb":false' in l, 3.0)
            send("VOL 62")
            assert recv_until(lambda l: l.startswith("P ") and '"vol":62' in l, 3.0)
            send("CLOSE")
            assert recv_until(lambda l: l.startswith("P ") and '"active":false' in l, 3.0)
            print("[PASS] Display switch, speed, captions, SponsorBlock, volume, close")

            # Idle CPU check (1 s)
            c0 = read_cpu_ms(proc.pid)
            time.sleep(1.0)
            c1 = read_cpu_ms(proc.pid)
            pss_end = read_pss_kb(proc.pid)
            print(f"[PASS] Memory: idle={pss_idle/1024:.2f} MB PSS, post-load={pss_end/1024:.2f} MB PSS; idle CPU={c1-c0:.2f} ms/s")

            bad.close()
            frozen.close()
            s.close()
            print("ALL APPORTD-YT TESTS PASSED!")
        finally:
            proc.terminate()
            try:
                proc.wait(timeout=3)
            except Exception:
                proc.kill()


if __name__ == "__main__":
    main()
