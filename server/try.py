#!/usr/bin/env python3
"""Tries a server in a world of its own: a private network, a made-up home, duo, Tailscale, rules and gaming programs and wall.

  ./try.py [SERVER] [NAME...]     all tests, or those whose name holds NAME
  ./try.py SERVER bench           how fast it is
"""
import hashlib, json, os, random, select, shutil, signal, socket, subprocess, sys, tempfile, threading, time
if os.environ.get("TRY") != "in":
    os.execvpe("unshare", ["unshare", "-rn", sys.executable, os.path.abspath(__file__), *sys.argv[1:]], {**os.environ, "TRY": "in"})
here = os.path.dirname(os.path.abspath(__file__))
server = os.path.abspath(sys.argv[1] if len(sys.argv) > 1 else here + "/apportd-server")
only = sys.argv[2:]
OMACE, PHONE, LAPTOP = "100.64.0.1", "100.64.0.3", "100.64.0.2"
for c in ["ip link set lo up"] + [f"ip addr add {a}/32 dev lo" for a in (OMACE, PHONE, LAPTOP)]: subprocess.run(c.split(), check=True)
top = tempfile.mkdtemp(prefix="apportd-try-"); home = top + "/home"; bin = top + "/bin"
for d in (home + "/.config/omarchy", home + "/.local/share/apportd", home + "/.local/bin", bin): os.makedirs(d)
conf = home + "/.config/omarchy/wall.json"; open(conf, "w").write('{\n "speed": 1,\n "look": "eyes"\n}\n')
apk = home + "/.local/share/apportd/apportd.apk"; body = random.randbytes(9_000_001); open(apk, "wb").write(body); open(apk[:-3] + "version", "w").write("14\n")

STATE = {"devices": [1], "machines": [{"name": n, "about": "x", "settings": {"volume": 50, "fans": 10, "mute": "off"}, "load": 1.5,
    "jobs": [{"id": n + "-1", "project": "p", "cmd": "c" * 200}], "recent": [{"id": f"{n}-old{i}"} for i in range(9)]} for n in ("omace", "acephos")]}
json.dump(STATE, open(top + "/state", "w"))
def program(path, words): open(path, "w").write(words); os.chmod(path, 0o755)
program(bin + "/duo", f"""#!/usr/bin/python3 -u
import json, sys, time, os
a = sys.argv[1:]; top = {top!r}
open(top + "/duo.log", "a").write(" ".join(a) + "\\n")
if a[0] == "status":
    if os.path.exists(top + "/duo.dead"): sys.exit(1)
    if os.path.exists(top + "/duo.slow"): time.sleep(2)
    print(open(top + "/state").read())
if a[0] == "log": print("\\033[32mgreen\\033[0m\\n10%\\r100%")
if a[0] == "stop": sys.exit(0 if a[1] == "omace-1" else 1)
if a[0] == "controls":
    open(top + "/controls.pid", "w").write(str(os.getpid()))
    for l in sys.stdin:
        w = l.split(); open(top + "/duo.log", "a").write("set " + l)
        if w[2] == "66": os._exit(1)
        if w[2] == "67": continue
        s = json.load(open(top + "/state"))
        for m in s["machines"]:
            if w[0] in ("both", m["name"]) and w[2] != "13": m["settings"][w[1]] = int(w[2]) if w[2].isdigit() else w[2]
        json.dump(s, open(top + "/state.new", "w")); os.rename(top + "/state.new", top + "/state")
        print(w[0], w[1], "no" if w[2] == "13" else "ok")
""")
program(bin + "/tailscale", f"""#!/usr/bin/python3
import json, os, sys, time
top = {top!r}
if os.path.exists(top + "/ts.dead"): sys.exit(1)
if sys.argv[1] == "ip": print({OMACE!r}); sys.exit()
time.sleep(.05)
p = lambda ip, os, u: {{"TailscaleIPs": [ip, "fd7a::1"], "OS": os, "UserID": u}}
print(json.dumps({{"Self": p({OMACE!r}, "linux", 7), "Peer": {{"a": p({LAPTOP!r}, "linux", 7), "b": p({PHONE!r}, "android", 7)}}}}, indent=1))
""")
DOCS = [{"id": f"rule:{i}", "text": "words é " * 40} for i in range(300)]
json.dump(DOCS, open(top + "/docs", "w"))
program(home + "/.local/bin/rules", f"""#!/usr/bin/python3 -u
import json, os, sys, time
top = {top!r}
if os.path.exists(top + "/rules.dead"): sys.exit(1)
assert sys.argv[1] == "app"
print(json.dumps({{"docs": json.load(open(top + "/docs"))}}))
def changes(k): print(json.dumps({{"changes": [{{"id": f"c{{k}}", "version": "v1", "state": "waiting", "title": "t", "says": "T", "why": "secret"}}, {{"id": "c0", "state": "applied"}}]}}))
changes(1); k = 0
for l in sys.stdin:
    r = json.loads(l); k += 1; open(top + "/rules.log", "a").write(l)
    if r.get("read") == "stop": sys.exit()
    if r.get("read") == "quiet": continue
    if r.get("read") == "news": changes(k + 1)
    if r.get("read") == "long": r["text"] = "x" * 3_000_000
    print(json.dumps({{"n": r["n"], "ok": True, "count": k, "got": r.get("text", "")}}))
""")
program(home + "/.local/bin/game", f"""#!/usr/bin/python3 -u
import json, os, sys, time
top = {top!r}
if os.path.exists(top + "/game.dead"): sys.exit(1)
assert sys.argv[1] == "app"
s = {{"state": "home", "since": 5, "busy": [], "why": "", "undo": False, "walls": ["arcade"], "wall": "arcade"}}
try: s = json.load(open(top + "/game.state"))
except OSError: pass
def say(**new): s.update(new); json.dump(s, open(top + "/game.state", "w")); print(json.dumps(s))
say()
for l in sys.stdin:
    r = json.loads(l); d = r["do"]; open(top + "/game.log", "a").write(d + "\\n"); a = dict(id=r["id"], ok=True)
    if os.path.exists(top + "/game.quiet"): continue
    if d == "go" and os.path.exists(top + "/game.busy"): a = dict(id=r["id"], ok=False, ask=True, busy=[dict(what="build", who="x", left=None)])
    elif d in ("go", "now"): say(state="leaving", since=6, undo=True, why="")
    elif d == "after": say(state="waiting", since=7)
    elif d == "cancel": say(state="home", since=8, undo=False)
    elif d == "home": say(state="home", since=9, why="Windows did not \\"start\\"")
    print(json.dumps(a))
""")
guard = top + "/notices"; os.mkdir(guard)
def notice(when, id, **what):
    open(f"{guard}/.{when}-{id}.json", "w").write(json.dumps(what)); os.rename(f"{guard}/.{when}-{id}.json", f"{guard}/{when}-{id}.json")

looks = []
def wall():
    d = socket.create_server(("127.0.0.1", 7669))
    def one(c):
        for l in c.makefile(): looks.append((time.monotonic(), l.strip()))
    while True: threading.Thread(target=one, args=(d.accept()[0],), daemon=True).start()
threading.Thread(target=wall, daemon=True).start()

run = None
def up(**env):
    global run
    run = subprocess.Popen([server], env={"HOME": home, "PATH": f"{bin}:/usr/bin", "APPORTD_GUARD": guard, **env}, stderr=open(top + "/err", "a"))
    for a in (OMACE, "127.0.0.1"):
        for _ in range(400):
            try: socket.create_connection((a, 7668)).close(); break
            except OSError: time.sleep(.01)
        else: raise SystemExit(f"it does not listen on {a}")
def down(): run.kill(); run.wait()

class Phone:
    def __init__(s, ip=PHONE, to=OMACE, hello="S"):
        s.t = socket.create_connection((to, 7668), source_address=(ip, 0)); s.t.setsockopt(6, 1, 1); s.b = b""; s.old = []
        if hello: s.say(hello)
    def say(s, *lines): s.t.sendall("".join(l + "\n" for l in lines).encode())
    def line(s, wait=3):
        end = time.monotonic() + wait
        while b"\n" not in s.b:
            left = end - time.monotonic()
            if left <= 0 or not select.select([s.t], [], [], left)[0]: return None
            d = s.t.recv(1 << 20)
            if not d: raise EOFError
            s.b += d
        l, s.b = s.b.split(b"\n", 1); return l.decode()
    def hears(s, tag, wait=3):
        end = time.monotonic() + wait
        while (l := s.line(max(end - time.monotonic(), 0))) is not None:
            if l.startswith(tag): return l
        raise AssertionError(f"nothing with {tag!r}")
    def silent(s, tag, wait=.3):
        try: l = s.hears(tag, wait)
        except AssertionError: return
        raise AssertionError(l[:200])
    def gone(s, wait=2):
        s.t.settimeout(wait)
        try:
            while s.t.recv(65536): pass
        except ConnectionResetError: pass
def get(req, to=OMACE, close=False):
    c = socket.create_connection((to, 7668)); c.sendall(req); out = b""
    if close: c.shutdown(1)
    c.settimeout(5)
    while d := c.recv(1 << 20): out += d
    h, _, b = out.partition(b"\r\n\r\n"); return h.decode(), b
def lines_of(f): return open(f"{top}/{f}").read().split("\n") if os.path.exists(f"{top}/{f}") else []
def until(f, wait=3):
    end = time.monotonic() + wait
    while not f():
        assert time.monotonic() < end, "it did not come"
        time.sleep(.005)
def flag(n, on): (open(f"{top}/{n}", "w").close() if on else os.path.exists(f"{top}/{n}") and os.remove(f"{top}/{n}"))

tests = []
def test(f): tests.append(f)

@test
def downloads():
    h, b = get(b"GET /apportd.apk HTTP/1.1\r\nHost: x\r\n\r\n"); assert "200 OK" in h and b == body and f"Content-Length: {len(body)}" in h
    h, b = get(b"GET / HTTP/1.1\r\n\r\n", close=True); assert b == body
    h, b = get(b"GET /apportd.apk HTTP/1.1\r\nRange: bytes=8999990-\r\n\r\n"); assert "206" in h and b == body[8999990:] and "bytes 8999990-9000000/9000001" in h
    h, b = get(b"GET /apportd.apk HTTP/1.1\r\nRange: bytes=9000001-\r\n\r\n"); assert "416" in h and not b
    h, b = get(b"HEAD /apportd.apk HTTP/1.1\r\n\r\n"); assert "9000001" in h and not b
    h, b = get(b"GET /nothing HTTP/1.1\r\n\r\n"); assert "404" in h
    h, b = get(b"GET /health HTTP/1.1\r\n\r\n", "127.0.0.1"); assert json.loads(b)["ok"]
    for _ in range(2):
        h, b = get(b"GET /apportd.json HTTP/1.1\r\n\r\n"); assert json.loads(b) == {"code": 14, "size": len(body), "sha256": hashlib.sha256(body).hexdigest()}, b
@test
def a_new_app_is_read_again():
    new = b"abc"; open(apk + ".new", "wb").write(new); os.rename(apk + ".new", apk); open(apk[:-3] + "version", "w").write("15\n")
    got = []; ts = [threading.Thread(target=lambda: got.append(json.loads(get(b"GET /apportd.json HTTP/1.1\r\n\r\n")[1]))) for _ in range(5)]
    [t.start() for t in ts]; [t.join() for t in ts]
    assert len(got) == 5 and all(g == {"code": 15, "size": 3, "sha256": hashlib.sha256(new).hexdigest()} for g in got), got
    assert Phone().hears("V ") == "V 15"
    os.remove(apk); assert "404" in get(b"GET /apportd.json HTTP/1.1\r\n\r\n")[0] and "404" in get(b"GET /apportd.apk HTTP/1.1\r\n\r\n")[0]
    open(apk, "wb").write(body); open(apk[:-3] + "version", "w").write("14\n")
@test
def a_slow_get_is_a_download_and_a_post_is_nothing():
    c = socket.create_connection((OMACE, 7668)); time.sleep(.4); c.sendall(b"GE"); time.sleep(.1); c.sendall(b"T /health HTTP/1.1\r\n"); time.sleep(.1); c.sendall(b"\r\n")
    assert b'"ok":true' in c.recv(4000)
    n = len(looks); p = Phone(hello=None); p.say("POST / HTTP/1.1", "L calm"); p.gone(); time.sleep(.1); assert len(looks) == n
@test
def a_download_that_stalls_holds_up_nobody():
    c = socket.create_connection((OMACE, 7668)); c.setsockopt(1, 8, 4096); c.sendall(b"GET / HTTP/1.1\r\n\r\n"); time.sleep(.2)
    p = Phone(); p.hears("L "); t = time.monotonic(); p.say("P"); p.hears("P"); assert time.monotonic() - t < .05
@test
def looks_reach_the_wall_every_phone_and_the_file():
    a, b, r = Phone(), Phone("127.0.0.1", "127.0.0.1"), Phone(hello="N"); assert a.hears("L ") and a.hears("V ") == "V 14"; b.hears("V ")
    a.say("L prism"); assert b.hears("L ") == "L prism" and a.hears("L ") == "L prism"; until(lambda: looks and looks[-1][1] == "L prism")
    until(lambda: json.load(open(conf)) == {"speed": 1, "look": "prism"}); r.silent("L ")
    n = len(looks); a.say("L nonsense", "L ", "L calm;x"); a.silent("L "); assert len(looks) == n
    a.say("look calm"); assert b.hears("L ") == "L calm"
@test
def a_line_goes_on_where_it_was():
    s = random.randrange(1 << 40); u = socket.socket(2, 2); u.bind((PHONE, 0)); u.settimeout(2)
    p = Phone(hello=None); p.say(f"lane {s:x}.1", "#1 S"); assert p.line() == "lane" and p.line().startswith("#1 L ")
    u.sendto(f"{s:x}.1 0\n#2 P\n".encode(), (OMACE, 7668)); u.sendto(f"{s:x}.1 0\n#2 P\n".encode(), (OMACE, 7668)); p.say("#2 P", "#3 P")
    got = [p.line(.4) for _ in range(5)]; assert sum("P" in (l or "").split() for l in got) == 2, got
    words = u.recv(4000).decode(); assert words.startswith(f"{s:x}.1 "), words
    # 5 before 4: it waits until 4 has come.
    n = len(looks); u.sendto(f"{s:x}.1 9\n#5 L eyes\n".encode(), (OMACE, 7668)); time.sleep(.15); assert len(looks) == n
    u.sendto(f"{s:x}.1 9\n#4 L prism\n#5 L eyes\n".encode(), (OMACE, 7668)); until(lambda: [l[1] for l in looks[n:]][-1:] == ["L eyes"])
    # The next connection: what it repeats does not happen again.
    n = len(looks); q = Phone(hello=None); q.say(f"lane {s:x}.2", "#4 L prism", "#5 L eyes", "#6 L calm"); p.gone(); until(lambda: len(looks) > n); time.sleep(.1)
    assert [l[1] for l in looks[n:]] == ["L calm"], looks[n:]
    q.t.close(); time.sleep(.1); q = Phone(hello=None); q.say(f"lane {s:x}.3", "#6 L calm", "#7 L prism"); until(lambda: len(looks) > n + 1); assert [l[1] for l in looks[n:]] == ["L calm", "L prism"]
    # The server is started anew: it counts from the oldest the phone still has.
    down(); up(); n = len(looks); q = Phone(hello=None); q.say(f"lane {s:x}.4", "#8 L eyes", "#9 L calm"); until(lambda: len(looks) > n and looks[-1][1] == "L calm")
@test
def what_a_phone_does_not_get_comes_again():
    s = random.randrange(1 << 40); u = socket.socket(2, 2); u.bind((PHONE, 0)); u.settimeout(.1)
    Phone().hears("M ")  # gaming's first word would go out with it
    p = Phone(hello=None); p.say(f"lane {s:x}.1"); p.line(); u.sendto(f"{s:x}.1 0 ?\n".encode(), (OMACE, 7668)); u.recv(4000)
    p.say("#1 P"); seen = []; end = time.monotonic() + .7
    while time.monotonic() < end:
        try: w = u.recv(4000).decode(); seen.append((time.monotonic(), w))
        except TimeoutError: pass
    seen = [t for t, w in seen if "#1 P" in w]; assert 3 <= len(seen) <= 6 and .035 < seen[1] - seen[0] < .06, [b - a for a, b in zip(seen, seen[1:])]
    u.sendto(f"{s:x}.1 1\n".encode(), (OMACE, 7668)); time.sleep(.1)
    try:
        while u.recv(4000): pass
    except TimeoutError: pass
    u.settimeout(.5)
    try: raise AssertionError(u.recv(4000))
    except TimeoutError: pass
@test
def the_state_while_a_page_is_open():
    p = Phone(); p.say("W 1"); d = json.loads(p.hears("D ")[2:]); m = d["machines"][0]
    assert "devices" not in d and "about" not in m and len(m["recent"]) == 6 and m["recent"][0]["id"] == "omace-old3" and len(m["jobs"][0]["cmd"]) == 161 and "project" not in m["jobs"][0] and m["load"] == 1.5
    t = time.monotonic(); n = [0]
    while time.monotonic() - t < 5: n[0] += bool(json.loads(p.hears("D ")[2:]))
    assert 2 <= n[0] <= 5, n
    q = Phone(); t = time.monotonic(); q.say("W 2"); q.hears("D "); took = time.monotonic() - t; assert took < .05, took
    until(lambda: json.loads(q.hears("D ")[2:])["full"] is True, 6); p.say("W 0"); q.say("W 0"); time.sleep(.5)
    n = len(lines_of("duo.log")); time.sleep(3.5); assert len(lines_of("duo.log")) == n, "it asks although nobody looks"
@test
def an_app_that_left_the_screen_gets_no_state_until_it_is_back():
    s = random.randrange(1 << 40); u = socket.socket(2, 2); u.bind((PHONE, 0)); here = lambda: u.sendto(f"{s:x}.1 0 ?\n".encode(), (OMACE, 7668))
    p = Phone(hello=None); p.say(f"lane {s:x}.1"); p.line(); here(); p.say("#1 W 1"); state = lambda wait: next((l for l in iter(lambda: p.line(wait), None) if l.split(" ", 1)[1].startswith("D ")), None)
    for _ in range(3): here(); assert state(3)
    time.sleep(8)
    while p.line(.1): pass
    n = len(lines_of("duo.log")); assert state(3) is None; assert len(lines_of("duo.log")) == n, "it asks although nobody looks"
    here(); t = time.monotonic(); assert state(1); took = time.monotonic() - t; assert took < .5, took
@test
def controls_are_made_at_once_and_the_state_agrees():
    p = Phone(); p.say("W 1"); p.hears("D "); time.sleep(.3)
    t = time.monotonic(); p.say("C both volume 70"); assert p.hears("R ") == "R both volume ok"; took = time.monotonic() - t; assert took < .05, took
    assert all(m["settings"]["volume"] == 70 for m in json.loads(p.hears("D ")[2:])["machines"]), "the old value came back"
    p.say("C omace volume 13"); assert p.hears("R ") == "R omace volume no"
    p.say("C omace power off", "C omace volume 101", "C omace volume 7;ls"); p.silent("R ")
    log = lines_of("duo.log"); assert not any("power" in l or "101" in l or ";" in l for l in log)
@test
def controls_that_die_are_asked_once_more():
    p = Phone(); p.say("W 1"); p.hears("D "); time.sleep(2.3); n = len(lines_of("duo.log"))
    p.say("C omace volume 66"); assert p.hears("R ", 6) == "R omace volume no"
    got = [l for l in lines_of("duo.log")[n - 1:] if l.startswith("set")]; assert got == ["set omace volume 66"] * 2, got
    p.say("C omace volume 20"); assert p.hears("R ") == "R omace volume ok"
@test
def jobs_and_logs():
    p = Phone(); p.say("W 1"); p.hears("D ")
    p.say("G omace-old3"); assert json.loads(p.hears("O ")[2:]) == {"id": "omace-old3", "log": "green\n100%"}
    p.say("X omace-1"); assert p.hears("K ") == "K omace-1 ok"; p.say("X acephos-1"); assert p.hears("K ") == "K acephos-1 no"
    p.say("X omace-old3", "X nope", "X --help", "G ../x"); p.silent("K ")
    flag("duo.dead", 1); assert p.hears("E ", 6) == "E duo didn't answer"; flag("duo.dead", 0); p.hears("D ", 6)
@test
def rules_are_read_by_all_and_decided_by_the_phone():
    p = Phone(hello="R -"); d = p.hears("D "); hash, docs = d[2:].split(" ", 1); assert json.loads(docs) == DOCS and json.loads(p.hears("C ")[2:])[0]["id"] == "c1"
    q = Phone(hello="R " + hash); assert q.hears("D ") == "D " + hash
    p.say('Q p-1 {"approve":"c1","version":"v1"}'); a = json.loads(p.hears("A p-1 ")[6:]); assert a["ok"], a
    q.say('Q p-1 {"approve":"c1","version":"v1"}'); assert json.loads(q.hears("A p-1 ")[6:]) == a, "decided twice"
    for ip, to in ((LAPTOP, OMACE), (OMACE, OMACE), ("127.0.0.1", "127.0.0.1")):
        c = Phone(ip, to, "R -"); n = len(lines_of("rules.log"))
        for i, r in enumerate(['{"approve":"c1"}', '{"commit":[]}', '{"undo":"c1"}', '{"read":"a","approve":"c1"}', '{"\\u0061pprove":"c1"}', '{"new":1}']):
            c.say(f"Q x-{i} {r}"); a = json.loads(c.hears(f"A x-{i} ")[6:]); assert not a["ok"] and a["why"].startswith("Only your phone"), a
        assert len(lines_of("rules.log")) == n; c.say('Q x-9 {"read":"rule:1"}'); assert json.loads(c.hears("A x-9 ")[6:])["ok"]
    flag("ts.dead", 1); p.say('Q p-2 {"approve":"c1"}'); a = json.loads(p.hears("A p-2 ")[6:]); flag("ts.dead", 0); assert "could not check" in a["why"]
    p.say("Q p-3 nonsense", 'Q p-4 {"read":"a"} {"approve":"c1"}', "Q", "Q "); p.silent("A ")
@test
def long_texts():
    p = Phone(hello="R -"); p.hears("C "); words = "é\\n" * 400_000
    p.say('Q p-7 {"commit":[],"text":"' + words + '"}'); a = json.loads(p.hears("A p-7 ", 20)[6:]); assert a["got"] == "é\n" * 400_000
    p.say('Q p-8 {"read":"long"}'); assert len(p.hears("A p-8 ", 10)) > 3_000_000
@test
def a_phone_that_takes_nothing_is_dropped_and_holds_up_nobody():
    p = Phone(hello="R -"); p.hears("C "); s = socket.create_connection((OMACE, 7668), source_address=(PHONE, 0)); s.sendall(b"R -\n" + b'Q s-1 {"read":"long"}\nQ s-2 {"read":"long"}\nQ s-3 {"read":"long"}\n'); time.sleep(.5)
    t = time.monotonic(); p.say('Q p-9 {"read":"a"}'); p.hears("A p-9 "); assert time.monotonic() - t < .1
    time.sleep(6); s.settimeout(1); n = 0
    try:
        while d := s.recv(1 << 20): n += len(d)
    except (ConnectionResetError, TimeoutError): pass
    assert n < 9_000_000, "it still gets everything"
@test
def news_goes_to_whoever_waits():
    n = Phone(hello="N"); assert n.hears("N ") == 'N [{"id":"c1","title":"T","version":"v1"}]'; p = Phone(hello="R -"); p.hears("C ")
    p.say('Q p-5 {"read":"news"}'); w = n.hears("N "); assert '"id":"c' in w and "secret" not in w, w; n.silent("L ")
@test
def a_rules_program_that_stops_is_started_again():
    p = Phone(hello="R -"); p.hears("C "); p.say('Q r-1 {"read":"quiet"}', 'Q r-2 {"read":"stop"}')
    got = sorted([p.hears("A "), p.hears("A ")]); assert "stopped before" in got[0] and "stopped before" in got[1], got
    assert "not running" in p.hears("E "); assert p.hears("D ", 5).count(" ") == 1; p.say('Q p-3 {"read":"a"}'); assert json.loads(p.hears("A p-3 ")[6:])["ok"]
def game(p): return json.loads(p.hears("M ").split(" ", 2)[2])
@test
def gaming_is_told_to_all_and_wished_by_the_phone():
    p, q = Phone(), Phone(); m = p.hears("M ").split(" ", 2); assert abs(int(m[1]) - time.time()) < 2 and json.loads(m[2])["state"] == "home"; game(q)
    for ip, to in ((LAPTOP, OMACE), (OMACE, OMACE), ("127.0.0.1", "127.0.0.1")):
        c = Phone(ip, to); c.say("M x-1 go"); a = json.loads(c.hears("Y x-1 ")[6:]); assert not a["ok"] and a["why"].startswith("Only your phone"), a
    flag("ts.dead", 1); p.say("M a-0 go"); a = p.hears("Y a-0 "); flag("ts.dead", 0); assert "could not check" in a
    p.say("M a-1 off", "M a-1", "M", "M a-1 go now", "M ../x go"); p.silent("Y "); assert not lines_of("game.log")
    flag("game.busy", 1); p.say("M a-1 go"); a = json.loads(p.hears("Y a-1 ")[6:]); assert a["ask"] and a["busy"][0]["what"] == "build"; flag("game.busy", 0)
    n = len(looks); p.say("L arcade"); p.silent("L "); assert len(looks) == n, "a gaming wall outside gaming"
    p.say("M a-2 go"); assert game(q)["state"] == "leaving"; assert json.loads(p.hears("Y a-2 ")[6:])["ok"]
    p.say("M a-2 go"); assert json.loads(p.hears("Y a-2 ")[6:])["ok"]; assert lines_of("game.log")[:-1] == ["go", "go"], "done twice"
    r = Phone(); r.say(*[f"M o-{i} {('now', 'cancel')[i % 2]}" for i in range(8)]); r.hears("Y o-7 "); assert lines_of("game.log")[-9:-1] == ["now", "cancel"] * 4, "out of order"
    t = time.monotonic(); p.say("M a-3 cancel"); p.hears("Y a-3 "); assert time.monotonic() - t < .03, "it asked again who this is"
@test
def gaming_walls_leave_the_normal_one_alone():
    p, q = Phone(), Phone(); p.say("L eyes"); p.hears("L eyes"); q.hears("L eyes"); p.say("M b-1 go"); p.hears("Y b-1 "); p.say("L arcade"); q.hears("L arcade"); p.hears("L arcade"); until(lambda: looks and looks[-1][1] == "L arcade")
    time.sleep(.05); assert json.load(open(conf))["look"] == "eyes"; assert Phone().hears("L ") == "L eyes"; p.say("L ../x", "L two words"); p.silent("L ")
    p.say("M b-2 cancel"); p.hears("Y b-2 ")
@test
def what_happened_goes_to_whoever_asks_for_it():
    now = int(time.time()); old = Phone(hello="N"); n = Phone(hello="N 2"); n.hears("N "); assert n.hears("F ") == "F []"
    notice(now - 30, "3", title="an install"); notice(now - 60, "1", tell=True, at=1, computer="omace", title="A new key \x1b was added", text="line\n" * 200); notice(now - 9 * 86400, "2", tell=True, title="old"); f = json.loads(n.hears("F ")[2:])
    assert len(f) == 1 and f[0]["title"].startswith("A new key") and f[0]["id"] == f"guard-{now - 60}-1" and len(f[0]["text"]) == 401, f
    p = Phone(); p.say("M c-1 go", "M c-2 home"); f = json.loads(n.hears("F ")[2:]); assert f[0]["text"] == 'Windows did not "start"' and f[1]["id"].startswith("guard-"), f
    old.silent("F "); assert json.loads(Phone(hello="N 2").hears("F ")[2:]) == f, "a late one hears something else"; p.say("M c-3 go"); f = json.loads(n.hears("F ")[2:]); assert len(f) == 1, f; p.say("M c-4 cancel")
    os.remove(f"{guard}/{now - 60}-1.json"); assert n.hears("F ") == "F []"
@test
def a_gaming_program_that_stops_is_started_again():
    p = Phone(); game(p); flag("game.quiet", 1); p.say("M d-1 go"); time.sleep(.2); kid = subprocess.run(["pgrep", "-P", str(run.pid), "-f", "bin/game"], capture_output=True, text=True).stdout.split(); os.kill(int(kid[0]), 9)
    assert "stopped before" in p.hears("Y d-1 "); flag("game.quiet", 0); p.silent("M ", 1); time.sleep(1.5); p.say("M d-2 go"); assert json.loads(p.hears("Y d-2 ")[6:])["ok"]; p.say("M d-3 cancel"); p.hears("Y d-3 ")
    flag("game.dead", 1); os.kill(int(subprocess.run(["pgrep", "-P", str(run.pid), "-f", "bin/game"], capture_output=True, text=True).stdout.split()[0]), 9)
    assert p.hears("M ", 9).endswith(" null"); assert Phone().hears("M ").endswith(" null"); p.say("M d-4 go"); assert "not running" in p.hears("Y d-4 "); flag("game.dead", 0); assert json.loads(p.hears("M ", 20).split(" ", 2)[2])["state"] == "home"
@test
def nonsense_harms_nobody():
    good = Phone(); good.hears("L "); r = random.Random(5); u = socket.socket(2, 2); verbs = ["S", "N", "R x", "W 1", "W 2", "W 0", "W", "C", "C omace volume", "Q a", "Q a {}", "X", "G", "lane", "lane a", "lane a.b", "#", "#1", "#1 ", "#1 P", "#99999999999999999999999 P", "L", "L ", "P", "ping", "", " ", "HTTP", "\r", "é", "G \u00a0", "look", "M", "M a go", "M a.b go go", "N 2"]
    for i in range(300):
        c = socket.create_connection((OMACE, 7668)); c.settimeout(.02); k = i % 4
        d = r.randbytes(r.randrange(1, 3000)) if k == 0 else ("\n".join(r.choice(verbs) for _ in range(30)) + "\n").encode() if k < 3 else b"GET " + r.randbytes(200) + b"\r\n\r\n"
        try: c.sendall(d); r.random() < .5 and c.shutdown(1); r.random() < .3 and c.recv(100)
        except OSError: pass
        c.close(); u.sendto(r.choice([b"", b"\n", b"a.b\n", b"a.b x\n", b"a.b 1\n#", b"a.b 1 ?\n#1 P\n\xff", r.randbytes(900)]), (OMACE, 7668))
    good.say("P"); good.hears("P"); assert run.poll() is None
@test
def many_phones():
    held = lambda: len(os.listdir(f"/proc/{run.pid}/fd")); before = held()
    ps = [Phone() for _ in range(60)]; [p.hears("V ") for p in ps]; ps[0].say("L prism"); [p.hears("L prism") for p in ps]; assert held() >= 60
    [p.t.close() for p in ps]; until(lambda: held() <= before + 3)
@test
def no_child_is_left_behind():
    time.sleep(1); z = [l for l in subprocess.run(["ps", "--ppid", str(run.pid), "-o", "stat=,args="], capture_output=True, text=True).stdout.splitlines() if l.startswith("Z")]; assert not z, z
@test
def tailscale_that_comes_up_late():
    down(); flag("ts.dead", 1); global runs; e = subprocess.Popen([server], env={"HOME": home, "PATH": f"{bin}:/usr/bin"}, stderr=subprocess.DEVNULL); time.sleep(.7)
    try:
        socket.create_connection(("127.0.0.1", 7668)).close()
        try: socket.create_connection((OMACE, 7668)); raise AssertionError("too early")
        except ConnectionRefusedError: pass
        flag("ts.dead", 0); time.sleep(3); socket.create_connection((OMACE, 7668)).close()
    finally: flag("ts.dead", 0); e.kill(); e.wait(); up()

def bench():
    """How long a line takes from the phone's socket to its effect, in microseconds: middle, 99th of 100, worst; then memory."""
    def show(name, t): t.sort(); print(f"{name:34} {t[len(t) // 2] * 1e6:6.0f} {t[len(t) * 99 // 100] * 1e6:6.0f} {t[-1] * 1e6:6.0f}", flush=True)
    others = [Phone() for _ in range(3)]; p = Phone(); time.sleep(.3); s = random.randrange(1 << 40); u = socket.socket(2, 2); u.bind((PHONE, 0))
    while p.line(.1): pass
    t = []
    for _ in range(1500): a = time.monotonic(); p.say("P"); p.line(); t.append(time.monotonic() - a); time.sleep(.001)
    show("answer over TCP", t); q = Phone(hello=None); q.say(f"lane {s:x}.1"); q.line(); u.sendto(f"{s:x}.1 0 ?\n".encode(), (OMACE, 7668)); u.recv(4000); t = []
    for i in range(1500):
        a = time.monotonic(); u.sendto(f"{s:x}.1 {i}\n#{i + 1} P\n".encode(), (OMACE, 7668))
        while f"#{i + 1} P".encode() not in u.recv(4000): pass
        t.append(time.monotonic() - a); time.sleep(.001)
    show("answer by datagram", t); t = []
    for i in range(600):
        n = len(looks); a = time.monotonic(); p.say("L " + ("eyes", "calm")[i % 2])
        while len(looks) == n: time.sleep(0)
        t.append(looks[-1][0] - a); time.sleep(.004)
    show("look, tap to the wall's program", t); t = []; [o.t.close() for o in others]
    p.say("W 1"); p.hears("D "); time.sleep(.3)
    for i in range(400): a = time.monotonic(); p.say(f"C omace fans {20 + i % 40}"); p.hears("R "); t.append(time.monotonic() - a); time.sleep(.004)
    show("control, there and back", t); p.say("W 0"); time.sleep(1); r = open(f"/proc/{run.pid}/smaps_rollup").read().split("\n")
    print("memory:", *[l.split()[0] + " " + l.split()[1] + " kB" for l in r if l.startswith(("Rss", "Pss:", "Private_Dirty"))]); c = lambda: sum(int(x) for x in open(f"/proc/{run.pid}/stat").read().split(")")[1].split()[11:13]); a = c(); time.sleep(5); print("processor while nothing happens:", c() - a, "ticks in 5 s")

up(); bad = 0
import atexit; atexit.register(lambda: run.kill())
if only == ["bench"]: bench(); down(); shutil.rmtree(top, ignore_errors=True); sys.exit()
for f in tests:
    if only and not any(o in f.__name__ for o in only): continue
    t = time.monotonic()
    try: f(); print(f"ok   {f.__name__.replace('_', ' ')}  {time.monotonic() - t:.1f} s", flush=True)
    except (Exception, AssertionError) as e:
        import traceback; bad += 1; tb = traceback.extract_tb(e.__traceback__)[-1]; first = traceback.extract_tb(e.__traceback__)[1] if len(traceback.extract_tb(e.__traceback__)) > 1 else tb
        print(f"BAD  {f.__name__.replace('_', ' ')}: {type(e).__name__} {str(e)[:300]} (line {first.lineno})", flush=True)
    for x in ("duo.dead", "duo.slow", "ts.dead", "rules.dead", "game.dead", "game.quiet", "game.busy"): flag(x, 0)
    if run.poll() is not None: print(f"     the server ended with {run.returncode}: {open(top + '/err').read()[-600:]}"); up()
down(); shutil.rmtree(top, ignore_errors=True); sys.exit(bad > 0)
