#!/usr/bin/env python3
"""Borne's screens against a real RomM, with pictures: a profile is paired and synced (core alone),
then Borne starts with its interface (on Linux under xvfb-run) and the debug pad walks through the
screens, taking a picture of each; every picture is checked (tests/shot_check.py) and then the
whole tour is run (tests/ui_tour.sh, which fails on any QML error).

    python3 tests/ui_shots.py <borne binary> <RomM url> <admin> <password> <pictures dir>
"""
import base64, json, os, re, subprocess, sys, tempfile, time, urllib.request

CORE, ROMM, ADMIN, PWD, OUT = sys.argv[1:6]
HERE = os.path.dirname(os.path.abspath(__file__))
opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
data_dir = tempfile.mkdtemp(prefix="borne-shots-")
env = {k: v for k, v in os.environ.items() if "proxy" not in k.lower()}
env.update(BORNE_DATA_DIR=data_dir, BORNE_DEBUG_INPUT="1")
# Linux: a display is needed for real pictures (CI: xvfb-run; Mesa draws with OpenGL). Offscreen
# uses Qt's software renderer, which draws no shader effect: the home, behind one, would be blank.
if sys.platform.startswith("linux"):
    if not env.get("DISPLAY"):
        sys.exit("FAILED: no display (run under xvfb-run)")
    env["QT_QPA_PLATFORM"] = "xcb"


def call(api, method, path, body=None):
    data = json.dumps(body).encode() if body is not None else None
    req = urllib.request.Request(api + path, data=data, method=method, headers={"Content-Type": "application/json"})
    with opener.open(req, timeout=30) as r:
        raw = r.read()
        return json.loads(raw or b"null") if "json" in r.headers.get("Content-Type", "") else raw


def romm(method, path, body=None):
    auth = "Basic " + base64.b64encode(f"{ADMIN}:{PWD}".encode()).decode()
    data = json.dumps(body).encode() if body is not None else None
    req = urllib.request.Request(ROMM + path, data=data, method=method, headers={"Authorization": auth, "Content-Type": "application/json"})
    with opener.open(req, timeout=30) as r:
        return json.loads(r.read() or b"null")


def wait(fn, timeout, label):
    end = time.time() + timeout
    while time.time() < end:
        v = fn()
        if v:
            return v
        time.sleep(0.5)
    sys.exit(f"FAILED: {label} (timed out)")


def start(args, log):
    p = subprocess.Popen([CORE, *args], env=env, stdout=log, stderr=subprocess.STDOUT)
    api = wait(lambda: (re.search(r"API (http://\S+)", open(log.name, errors="replace").read()) or [None, None])[1], 20, "core start")
    return p, api


def stop(p):
    p.terminate()
    try:
        p.wait(10)
    except subprocess.TimeoutExpired:
        p.kill()


# 1. A paired profile with a synced library, prepared by the core alone.
log1 = open(os.path.join(data_dir, "prepare.log"), "w")
core, api = start(["--no-ui"], log1)
call(api, "POST", "/api/v1/server", {"url": ROMM})
profile = call(api, "POST", "/api/v1/profiles", {"name": "Light"})
code = call(api, "POST", f"/api/v1/profiles/{profile['id']}/pair")["user_code"]
pending = romm("GET", f"/api/auth/device/pending/{code}")
romm("POST", "/api/auth/device/approve", {"user_code": code, "approved_scopes": pending["allowed_scopes"]})
wait(lambda: (call(api, "GET", "/api/v1/status")["pairing"] or {}).get("state") == "approved", 30, "pairing")
wait(lambda: (lambda s: not s["running"] and s["last_sync"])(call(api, "GET", "/api/v1/status")["sync"]), 90, "sync")
wait(lambda: call(api, "GET", "/api/v1/status")["sync"]["covers_pending"] == 0, 90, "covers")
stop(core)

# 2. Borne with its interface: one picture per screen.
log_path = os.path.join(data_dir, "borne.log")
log2 = open(log_path, "w")
core, api = start([], log2)
wait(lambda: "frame shown" in open(log_path, errors="replace").read(), 30, "first frame")
time.sleep(4)


def pad(*actions):
    for a in actions:
        if isinstance(a, (int, float)):
            time.sleep(a)
        else:
            call(api, "POST", f"/api/v1/debug/pad?action={a}")
            time.sleep(0.35)


shots = []


def shot(name):
    path = call(api, "POST", f"/api/v1/debug/shot?name={name}")["path"]
    wait(lambda: os.path.exists(path) and os.path.getsize(path) > 0, 10, f"picture {name}")
    time.sleep(0.4)
    shots.append(path)


shot("profiles")
pad("a", 6)
# First launch: the consoles to show, all kept.
shot("consoles")
pad("start", 3)
shot("home")
pad("rb", 2)
shot("store")
pad("a", 2, "x", 1)
shot("store-filters")
pad("b", 1, "right", "a", 3)
shot("game-page")
pad("y", 2)
shot("game-settings")
pad("b", 1, "b", 1, "b", 1, "lb", 1)
pad("start", 2)
shot("settings")
pad("b", 1, "r3", 1.5)
shot("downloads")
pad("b", 1)

times = re.findall(r"(frame|library) shown (\d+) ms", open(log_path, errors="replace").read())
print("Startup with a library: " + ", ".join(f"{k} {v} ms" for k, v in times))
os.makedirs(OUT, exist_ok=True)
for p in shots:
    os.replace(p, os.path.join(OUT, os.path.basename(p)))
checked = subprocess.run([sys.executable, os.path.join(HERE, "shot_check.py"), *[os.path.join(OUT, os.path.basename(p)) for p in shots]])
if checked.returncode:
    stop(core)
    sys.exit("FAILED: a screen looks blank")

# 3. The full tour on the same Borne (back to the profiles screen first).
stop(core)
log3 = open(os.path.join(data_dir, "tour.log"), "w")
core, api = start([], log3)
wait(lambda: "frame shown" in open(log3.name, errors="replace").read(), 30, "first frame")
time.sleep(3)
tour = subprocess.run(["bash", os.path.join(HERE, "ui_tour.sh"), log3.name])
stop(core)
sys.exit(tour.returncode)
