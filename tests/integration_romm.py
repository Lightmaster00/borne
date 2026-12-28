"""End-to-end test of the Borne core against a real RomM server.

    python3 tests/integration_romm.py <borne binary> <RomM url> <admin> <password> <account 2> <password 2>

Starts the core without a UI in a temporary data directory, then checks:
server, profiles, pairing (approved through the RomM API as if from a phone), catalog and cover
sync, downloads (simple, extracted zip, large file interrupted by killing the core and then
resumed), local deletion, versions of a game grouped with per-profile choices, the Borne virtual
mount (a linked game read from RomM on demand, nothing else exposed), a second profile on another
RomM account, offline use.
"""
import base64, hashlib, json, os, re, shutil, signal, subprocess, sys, tempfile, time, urllib.request

CORE, ROMM, ADMIN, PWD, USER2, PWD2 = sys.argv[1:7]
opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))  # everything is local
data_dir = tempfile.mkdtemp(prefix="borne-it-")
env = {k: v for k, v in os.environ.items() if "proxy" not in k.lower()}
env["BORNE_DATA_DIR"] = data_dir
env["BORNE_DEBUG_INPUT"] = "1"  # the tests' own routes (save sync)
passed = []

def check(cond, label):
    if not cond:
        print(f"FAILED: {label}")
        sys.exit(1)
    passed.append(label)
    print(f"  ok  {label}")

def start_core():
    p = subprocess.Popen([CORE, "--no-ui"], env=env, stderr=subprocess.PIPE, text=True)
    api = None
    deadline = time.time() + 15
    while time.time() < deadline and api is None:
        line = p.stderr.readline()
        m = re.search(r"API (http://\S+)", line)
        if m:
            api = m.group(1)
    assert api, "the core did not start"
    # Drain stderr in the background so the core never blocks.
    import threading
    threading.Thread(target=lambda: [None for _ in p.stderr], daemon=True).start()
    return p, api

def call(api, method, path, body=None):
    data = json.dumps(body).encode() if body is not None else None
    req = urllib.request.Request(api + path, data=data, method=method, headers={"Content-Type": "application/json"})
    try:
        with opener.open(req, timeout=30) as r:
            raw = r.read()
            ctype = r.headers.get("Content-Type", "")
            return r.status, (json.loads(raw or b"null") if "json" in ctype else raw.decode(errors="replace"))
    except urllib.error.HTTPError as e:
        raw = e.read()
        try:
            return e.code, json.loads(raw or b"null")
        except ValueError:
            return e.code, raw.decode(errors="replace")

def romm(method, path, body=None, user=ADMIN, pwd=PWD):
    auth = "Basic " + base64.b64encode(f"{user}:{pwd}".encode()).decode()
    data = json.dumps(body).encode() if body is not None else None
    req = urllib.request.Request(ROMM + path, data=data, method=method,
                                 headers={"Authorization": auth, "Content-Type": "application/json"})
    with opener.open(req, timeout=30) as r:
        return json.loads(r.read() or b"null")

def romm_form(method, path, fields, user=ADMIN, pwd=PWD, headers=None):
    """RomM's form endpoints (collections, manuals): multipart/form-data."""
    auth = "Basic " + base64.b64encode(f"{user}:{pwd}".encode()).decode()
    b = "borne-test-boundary"
    data = "".join(f'--{b}\r\nContent-Disposition: form-data; name="{k}"\r\n\r\n{v}\r\n' for k, v in fields.items()) + f"--{b}--\r\n"
    req = urllib.request.Request(ROMM + path, data=data.encode(), method=method,
                                 headers={"Authorization": auth, "Content-Type": f"multipart/form-data; boundary={b}", **(headers or {})})
    with opener.open(req, timeout=30) as r:
        return json.loads(r.read() or b"null")

def romm_upload(path, file_name, content, user=ADMIN, pwd=PWD):
    """A save sent to RomM as another device would (multipart saveFile). Returns (status, answer)."""
    auth = "Basic " + base64.b64encode(f"{user}:{pwd}".encode()).decode()
    b = "borne-test-boundary"
    data = (f'--{b}\r\nContent-Disposition: form-data; name="saveFile"; filename="{file_name}"\r\n'
            f'Content-Type: application/octet-stream\r\n\r\n').encode() + content + f"\r\n--{b}--\r\n".encode()
    req = urllib.request.Request(ROMM + path, data=data, method="POST",
                                 headers={"Authorization": auth, "Content-Type": f"multipart/form-data; boundary={b}"})
    try:
        with opener.open(req, timeout=30) as r:
            return r.status, json.loads(r.read() or b"null")
    except urllib.error.HTTPError as e:
        return e.code, e.read().decode(errors="replace")

def wait(fn, timeout, label):
    deadline = time.time() + timeout
    while time.time() < deadline:
        v = fn()
        if v:
            return v
        time.sleep(0.5)
    check(False, f"{label} (timed out)")

def pair(api, profile_id, user, pwd):
    s, pairing = call(api, "POST", f"/api/v1/profiles/{profile_id}/pair")
    check(s == 200 and pairing["state"] == "waiting" and len(pairing["user_code"]) >= 4, f"pairing code shown ({user})")
    s, svg = call(api, "GET", "/api/v1/pairing/qr.svg")
    check(s == 200 and svg.lstrip().startswith("<?xml") or "<svg" in svg, f"pairing QR code generated ({user})")
    # The phone: the user approves the code in RomM.
    pending = romm("GET", f"/api/auth/device/pending/{pairing['user_code']}", user=user, pwd=pwd)
    romm("POST", "/api/auth/device/approve",
         {"user_code": pairing["user_code"], "approved_scopes": pending["allowed_scopes"]}, user=user, pwd=pwd)
    done = wait(lambda: (lambda st: st if st["pairing"] and st["pairing"]["state"] != "waiting" else None)(call(api, "GET", "/api/v1/status")[1]), 30, "pairing")
    check(done["pairing"]["state"] == "approved", f"pairing approved ({user})")

def wait_sync(api):
    def done():
        st = call(api, "GET", "/api/v1/status")[1]["sync"]
        return st if (not st["running"] and st["last_sync"]) or st["error"] else None
    return wait(done, 60, "sync")

def wait_download(api, rom_id, timeout=120):
    def done():
        g = call(api, "GET", f"/api/v1/games/{rom_id}")[1]["game"]
        if g["local_state"] == "local":
            return g
        dl = [d for d in call(api, "GET", "/api/v1/downloads")[1] if d["rom_id"] == rom_id]
        if dl and dl[0]["state"] == "failed":
            print("   error:", dl[0]["error"]); return g
        return None
    return wait(done, timeout, f"download {rom_id}")

try:
    core, api = start_core()
    print("Server and profiles")
    s, r = call(api, "POST", "/api/v1/server", {"url": "127.0.0.1:1"})
    check(s == 502, "unreachable server refused with a clear message")
    s, r = call(api, "POST", "/api/v1/server", {"url": ROMM})
    check(s == 200 and r["version"], "RomM server checked and saved")
    s, p1 = call(api, "POST", "/api/v1/profiles", {"name": "Light"})
    check(s == 200 and not p1["paired"], "local profile created")
    s, _ = call(api, "POST", "/api/v1/profiles", {"name": ""})
    check(s == 400, "empty profile name refused")

    print("Pairing")
    pair(api, p1["id"], ADMIN, PWD)
    st = call(api, "GET", "/api/v1/status")[1]
    check(st["active_profile"]["id"] == p1["id"] and st["active_profile"]["romm_user"] == ADMIN, "active profile bound to the RomM account")
    secret_file = os.path.join(data_dir, "secrets", p1["id"] + ".token")
    check(oct(os.stat(secret_file).st_mode & 0o777) == "0o600", "token stored as 0600")
    with open(os.path.join(data_dir, "state.db"), "rb") as f:
        check(b"rmm_" not in f.read(), "no token in the SQLite database")

    print("Catalog")
    sync = wait_sync(api)
    check(sync["error"] is None and sync["total"] == 36, "36 ROMs synced from RomM")
    wait(lambda: call(api, "GET", "/api/v1/status")[1]["sync"]["covers_pending"] == 0, 60, "covers")
    lib = call(api, "GET", "/api/v1/library")[1]
    covers = [g for g in lib if g["cover_local"] and os.path.exists(g["cover_local"])]
    check(len(lib) == 31, "36 ROMs shown as 31 games (versions grouped)")
    check(len(covers) == 31, "31 covers cached locally")
    # Hack-ROMs: games of their own, even with the official game's title; the versions of one
    # together, the latest shown, whichever way it was made.
    hacks = {g["name"]: g for g in lib if g["hack"]}
    check(set(hacks) == {"Crystal Knights", "Iron Odyssey Redux v1.3"}, f"2 hack-ROMs, beside their official games ({', '.join(sorted(hacks))})")
    check(hacks["Iron Odyssey Redux v1.3"]["version_count"] == 2, "a hack's two versions grouped (one from RomM's patcher)")
    knights = [g for g in lib if g["name"] == "Crystal Knights" and not g["hack"]]
    check(len(knights) == 1 and knights[0]["version_count"] == 3, "the official game keeps its own versions only")
    plats = call(api, "GET", "/api/v1/platforms")[1]
    check({p["slug"] for p in plats} >= {"nes", "genesis", "ngc", "ps2", "switch"}, "5 platforms")

    # The profile's RomM collections, as Borne's games (the home's collections).
    picked = [g for g in lib if g["version_count"] >= 1][:2]
    coll = romm_form("POST", "/api/collections", {"name": "Borne test collection"})
    romm_form("PUT", f"/api/collections/{coll['id']}", {"rom_ids": json.dumps([g["rom_id"] for g in picked])})
    # The core drops a sync asked within 3 s of the last one, and a sync can end in the second the
    # last one did (last_sync is in seconds): ask again until the collection is there.
    def collection_synced():
        call(api, "POST", "/api/v1/sync", {})
        time.sleep(4)
        st = call(api, "GET", "/api/v1/status")[1]["sync"]
        found = [c for c in call(api, "GET", "/api/v1/collections")[1] if c["name"] == "Borne test collection"]
        return found if not st["running"] and found else None
    mine = wait(collection_synced, 90, "sync")
    check(len(mine) == 1 and sorted(mine[0]["groups"]) == sorted(g["group_key"] for g in picked),
          "a RomM collection shown with its games (groups)")
    romm("DELETE", f"/api/collections/{coll['id']}")

    # A game's manual from RomM: shown on its page, read on screen (a Markdown one comes as text).
    game = picked[0]
    romm_form("POST", f"/api/roms/{game['rom_id']}/manuals", {"manual.md": "# Manual\n\nPress **A** to jump."},
              headers={"x-upload-filename": "manual.md"})
    # The core drops a sync asked within 3 s of the last one, and a sync can end in the second the
    # last one did (last_sync is in seconds): ask again until the manual is there.
    def manual_synced():
        call(api, "POST", "/api/v1/sync", {})
        time.sleep(4)
        f = call(api, "GET", f"/api/v1/games/{game['rom_id']}/facts")[1]
        return f if f.get("manual") else None
    facts = wait(manual_synced, 60, "manual synced")
    s, man = call(api, "GET", f"/api/v1/games/{game['rom_id']}/manual")
    check(facts.get("manual") is True and s == 200 and man.get("kind") == "markdown" and "Press **A** to jump." in man.get("text", ""),
          "a game's manual from RomM, read through Borne")
    other = picked[1]
    s, err = call(api, "GET", f"/api/v1/games/{other['rom_id']}/manual")
    check(not call(api, "GET", f"/api/v1/games/{other['rom_id']}/facts")[1].get("manual") and s != 200, "no manual: none offered")
    romm("DELETE", f"/api/roms/{game['rom_id']}/manuals")

    # The contract with the interface: the fields its screens read (Main.qml toRow, the status
    # bar, the settings' sections). A field renamed or dropped in the core breaks a screen with no
    # error in QML: it fails here.
    LIBRARY_FIELDS = {"alt_names", "art_kinds", "cover_local", "cover_stamp", "criteria", "download_error", "download_received",
                      "download_state", "download_total", "favourite", "fs_size", "genres", "group_key", "last_played",
                      "linked", "local_state", "media_sizes", "name", "other_installed", "platform_name", "platform_slug",
                      "play_seconds", "players", "players_max", "regions", "rom_id", "spine_color", "summary", "themes", "version_count",
                      "video_remote", "year"}
    missing = {f for g in lib for f in LIBRARY_FIELDS if f not in g}
    check(not missing, "library: every field the interface reads" + (f" (missing: {sorted(missing)})" if missing else ""))
    st = call(api, "GET", "/api/v1/status")[1]
    missing = {"active_profile", "data_dir", "games", "online", "profiles", "server_url", "sync"} - set(st)
    check(not missing, "status: every field the interface reads" + (f" (missing: {sorted(missing)})" if missing else ""))
    missing = {"total", "done", "running", "error", "covers_pending"} - set(st["sync"])
    check(not missing, "status.sync: every field the interface reads" + (f" (missing: {sorted(missing)})" if missing else ""))
    sett = call(api, "GET", "/api/v1/settings")[1]
    missing = {"dev", "display", "emulators", "install_mode", "save_sync", "screenscraper", "stream", "system_files",
               "system_pics", "update"} - set(sett)
    check(not missing, "settings: every section the interface reads" + (f" (missing: {sorted(missing)})" if missing else ""))
    one = call(api, "GET", f"/api/v1/games/{lib[0]['rom_id']}")[1]
    missing = {"game", "versions", "chosen_version", "emulator", "emu_language", "emu_languages", "languages", "device",
               "equipment", "warnings", "install_mode"} - set(one)
    missing |= {"game." + f for f in ("rom_id", "name", "platform_slug", "group_key", "extra", "local_state") if f not in one.get("game", {})}
    check(not missing, "game page: the fields it reads" + (f" (missing: {sorted(missing)})" if missing else ""))
    nes = call(api, "GET", "/api/v1/library?platform=nes")[1]
    check(len(nes) == 14, "platform filter")
    nes = [g for g in nes if not g["hack"]]

    print("Versions")
    def crystal(lang):
        return [g for g in call(api, "GET", f"/api/v1/library?platform=nes&lang={lang}")[1] if g["name"].startswith("Crystal") and not g["hack"]][0]
    fr, en = crystal("fr"), crystal("en")
    check(fr["version_count"] == 3 and "French" in fr["langs"], "French UI: the version with French shown first")
    check("USA" in en["regions"], "English UI: the USA version shown first")
    page = call(api, "GET", f"/api/v1/games/{fr['rom_id']}")[1]
    check(len(page["versions"]) == 3 and page["emu_language"] == "auto" and "ja" in page["emu_languages"], "game page lists every version")
    japan = [v for v in page["versions"] if "Japan" in v["regions"]][0]
    s, _ = call(api, "POST", f"/api/v1/games/{fr['rom_id']}/prefs", {"version": japan["rom_id"], "emu_language": "ja"})
    check(s == 200 and crystal("fr")["rom_id"] == japan["rom_id"], "chosen version kept for the profile")
    check(call(api, "GET", f"/api/v1/games/{fr['rom_id']}")[1]["emu_language"] == "ja", "emulator language kept for the profile")
    s, _ = call(api, "POST", f"/api/v1/games/{fr['rom_id']}/prefs", {"version": nes[5]["rom_id"]})
    check(s == 400, "a version of another game refused")
    s, _ = call(api, "POST", f"/api/v1/games/{fr['rom_id']}/prefs", {"version": None, "emu_language": "auto"})
    check(crystal("fr")["rom_id"] == fr["rom_id"], "choice reset to automatic")
    check(len(call(api, "GET", "/api/v1/library?q=zip")[1]) == 2, "search by name")
    s, r = call(api, "GET", "/api/v1/file?path=/etc/passwd".replace("/api/v1", ""))
    check(s == 403, "files outside the allowed folders refused")

    print("Downloads")
    small = nes[0]
    call(api, "POST", f"/api/v1/games/{small['rom_id']}/download")
    g = wait_download(api, small["rom_id"])
    check(g["local_state"] == "local" and os.path.exists(g["local_main"]), "NES game installed")
    with open(g["local_main"], "rb") as f:
        check(hashlib.sha1(f.read()).hexdigest() == small["sha1"], "SHA-1 identical to RomM")
    s, _ = call(api, "POST", f"/api/v1/games/{small['rom_id']}/download")
    check(s == 400, "downloading an installed game again refused")

    zipped = [x for x in lib if x["fs_name"].endswith(".zip")][0]
    call(api, "POST", f"/api/v1/games/{zipped['rom_id']}/download")
    g = wait_download(api, zipped["rom_id"])
    check(g["local_state"] == "local" and g["local_main"].endswith(".md"), "zip archive extracted, .md main file")
    check(not os.path.exists(os.path.join(g["local_dir"], zipped["fs_name"])), "archive removed after extraction")

    big = [x for x in lib if x["name"].startswith("Big")][0]
    # Rate limited to ~20 MB/s to kill the core in the middle of the transfer.
    core.send_signal(signal.SIGTERM); core.wait()
    env["BORNE_DEBUG_DL_KBPS"] = "20480"
    core, api = start_core()
    # RomM's web server log, where a resumed download shows as a 206: the development setup's
    # nginx, or (BORNE_IT_NGINX_LOG) a file the RomM container's log is written to.
    nginx_log = os.environ.get("BORNE_IT_NGINX_LOG", "/var/log/nginx/access.log")
    log_mark = os.path.getsize(nginx_log) if os.path.exists(nginx_log) else 0
    call(api, "POST", f"/api/v1/games/{big['rom_id']}/download")
    staging = os.path.join(data_dir, "library", ".staging", str(big["rom_id"]))
    def partial():
        for root, _, files in os.walk(staging):
            for f in files:
                if f.endswith(".part") and os.path.getsize(os.path.join(root, f)) > 8 * 1024 * 1024:
                    return os.path.getsize(os.path.join(root, f))
    size_before = wait(partial, 60, "start of the large download")
    big_dl = [d for d in call(api, "GET", "/api/v1/downloads")[1] if d["rom_id"] == big["rom_id"]][0]
    s, _ = call(api, "POST", f"/api/v1/downloads/{big_dl['id']}/pause")
    paused = wait(lambda: [d for d in call(api, "GET", "/api/v1/downloads")[1] if d["id"] == big_dl["id"] and d["state"] == "paused"], 20, "pause")
    check(s == 200 and paused and partial(), "a download paused keeps its partial files")
    s, _ = call(api, "POST", f"/api/v1/downloads/{big_dl['id']}/resume")
    check(s == 200, "a paused download resumed")
    size_before = wait(lambda: (lambda p: p if p and p > size_before else None)(partial()), 60, "the large download going on")
    core.send_signal(signal.SIGKILL)  # hard stop (crash, power off)
    core.wait()
    check(size_before < big["fs_size"], f"stopped mid-transfer ({size_before // 1048576} MB of {big['fs_size'] // 1048576})")
    env.pop("BORNE_DEBUG_DL_KBPS")
    check(not os.path.exists(os.path.join(data_dir, "library", "genesis", str(big["rom_id"]))), "no half-installed game after the stop")
    core, api = start_core()
    g = wait_download(api, big["rom_id"], 180)
    check(g["local_state"] == "local", f"download resumed after restart ({size_before // 1048576} MB already there)")
    with open(g["local_main"], "rb") as f:
        h = hashlib.sha1()
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    check(h.hexdigest() == big["sha1"], "large resumed file intact (SHA-1)")
    if os.path.exists(nginx_log) and os.path.getsize(nginx_log) > log_mark:
        with open(nginx_log, errors="replace") as f:
            f.seek(log_mark)
            # nginx's combined format ('" 206 ') or the RomM image's (' 206 |').
            lines = f.readlines()
        # Only a log of the game's requests tells (the RomM image does not log its downloads). The
        # path as asked (Big%20Download) or decoded (Big Download), depending on the log.
        web = [l for l in lines if re.search(r'"(GET|HEAD) |\| (GET|HEAD) ', l) and ("Big%20Download" in l or "Big Download" in l)]
        ranged = [l for l in web if re.search(r'" 206 | 206 \|', l)]
        if web:
            check(len(ranged) >= 1, "resumed with a Range request (HTTP 206), without downloading everything again")
        else:
            print("  --  resumed download's Range request not checked: the server does not log its downloads")
    check(not os.path.exists(staging), "temporary folder cleaned up")

    print("Cancellation and deletion")
    other = nes[1]
    call(api, "POST", f"/api/v1/games/{other['rom_id']}/download")
    call(api, "POST", f"/api/v1/games/{big['rom_id']}/download")  # already installed: refused, not queued
    dls = call(api, "GET", "/api/v1/downloads")[1]
    pending = [d for d in dls if d["rom_id"] == other["rom_id"] and d["state"] in ("queued", "downloading", "verifying")]
    if pending:
        call(api, "DELETE", f"/api/v1/downloads/{pending[0]['id']}")
    # A cancelled running download stops a moment later: clear once nothing is running.
    wait(lambda: not [d for d in call(api, "GET", "/api/v1/downloads")[1] if d["state"] in ("queued", "downloading", "verifying", "extracting")], 30, "downloads settled")
    s, cl = call(api, "DELETE", "/api/v1/downloads")
    check(s == 200 and not [d for d in cl["downloads"] if d["state"] in ("done", "cancelled")], "finished and cancelled downloads cleared from the list")
    s, _ = call(api, "DELETE", f"/api/v1/games/{small['rom_id']}/local")
    check(s == 200 and call(api, "GET", f"/api/v1/games/{small['rom_id']}")[1]["game"]["local_state"] == "remote", "local deletion (the game stays on RomM)")
    check(romm("GET", f"/api/roms/{small['rom_id']}")["id"] == small["rom_id"], "game still present in RomM")

    print("Virtual mount")
    settings = call(api, "GET", "/api/v1/settings")[1]
    mount = settings["stream"]["path"]
    check(settings["stream"]["available"] and settings["install_mode"] == "download", "virtual mount ready, download by default")
    check(os.listdir(mount) == [], "nothing exposed before a game is linked")
    target = [g for g in lib if g["name"].startswith("Thunder")][0]
    s, r = call(api, "POST", f"/api/v1/games/{target['rom_id']}/link")
    check(s == 200 and os.path.isfile(r["path"]), "linked game visible in the mount")
    check(os.listdir(mount) == ["genesis"] and os.listdir(os.path.join(mount, "genesis")) == [str(target["rom_id"])], "only the linked game is exposed")
    with open(r["path"], "rb") as f:
        check(hashlib.sha1(f.read()).hexdigest() == target["sha1"], "file read from RomM through the mount (SHA-1)")
    check(any(g["rom_id"] == target["rom_id"] for g in call(api, "GET", "/api/v1/library?local=1")[1]), "linked game listed with installed games")
    tabs = call(api, "GET", "/api/v1/library/tabs")[1]
    check(tabs["local"] == len(call(api, "GET", "/api/v1/library?local=1")[1]), "Installed tab count matches its list")
    call(api, "POST", f"/api/v1/games/{target['rom_id']}/favourite", {"on": True})
    fav = call(api, "GET", "/api/v1/library/tabs")[1]["fav"]
    check(fav == tabs["fav"] + 1 and any(g["rom_id"] == target["rom_id"] for g in call(api, "GET", "/api/v1/library?fav=1")[1]), "favourite counted in the Favourites tab")
    call(api, "POST", f"/api/v1/games/{target['rom_id']}/favourite", {"on": False})
    check(call(api, "GET", "/api/v1/library/tabs")[1]["fav"] == tabs["fav"], "favourite removed from the Favourites tab")
    emu = call(api, "GET", f"/api/v1/games/{target['rom_id']}/emulator")[1]
    check(emu.get("own") is None and len(emu.get("choices", [])) > 0, "game emulator: the console's by default, choices listed")
    other = emu["choices"][-1]["id"]
    call(api, "POST", f"/api/v1/games/{target['rom_id']}/emulator", {"engine": other})
    check(call(api, "GET", f"/api/v1/games/{target['rom_id']}/emulator")[1].get("own") == other, "game emulator set for this game only")
    call(api, "POST", f"/api/v1/games/{target['rom_id']}/emulator", {"engine": None})
    check(call(api, "GET", f"/api/v1/games/{target['rom_id']}/emulator")[1].get("own") is None, "game emulator back to the console's")
    s, rb = call(api, "POST", f"/api/v1/games/{big['rom_id']}/link")
    with open(rb["path"], "rb") as f, open(call(api, "GET", f"/api/v1/games/{big['rom_id']}")[1]["game"]["local_main"], "rb") as local:
        ok_ranges = True
        for off in (0, 4 * 1024 * 1024 - 100, 50 * 1024 * 1024 + 123, big["fs_size"] - 5000):
            f.seek(off); local.seek(off)
            ok_ranges &= f.read(1 << 20) == local.read(1 << 20)
    check(ok_ranges, "random reads across blocks match the file")
    call(api, "DELETE", f"/api/v1/games/{big['rom_id']}/link")
    s, _ = call(api, "DELETE", f"/api/v1/games/{target['rom_id']}/link")
    check(s == 200 and os.listdir(mount) == [], "unlinked games disappear from the mount")
    check(not os.path.exists(os.path.join(data_dir, "cache", "stream", str(target["rom_id"]))), "their cached blocks are removed")
    s, st = call(api, "POST", "/api/v1/settings", {"install_mode": "stream"})
    check(s == 200 and st["install_mode"] == "stream", "install mode setting")
    s, _ = call(api, "POST", "/api/v1/settings", {"install_mode": "nfs"})
    check(s == 400, "unknown install mode refused")

    print("Save sync with RomM's Device Sync")
    me = [p for p in call(api, "GET", "/api/v1/profiles")[1] if p["id"] == p1["id"]][0]
    game = lib[0]
    rid = game["rom_id"]
    sync = {"rom_id": rid, "system": "nes", "program": "retroarch", "emulator": "fceumm",
            "rom": os.path.join(data_dir, "roms", "Sync Test.nes")}
    srm = os.path.join(data_dir, "profiles", p1["id"], "saves", "nes", "Sync Test.srm")
    os.makedirs(os.path.dirname(srm), exist_ok=True)
    def local(content):
        with open(srm, "wb") as f:
            f.write(content)
        t = time.time() + 2
        os.utime(srm, (t, t))
    def remote():
        saves = [x for x in romm("GET", f"/api/saves?rom_id={rid}") if x["file_name"] == "Sync Test.srm"]
        newest = max(saves, key=lambda x: x["updated_at"])
        auth = "Basic " + base64.b64encode(f"{ADMIN}:{PWD}".encode()).decode()
        with opener.open(urllib.request.Request(ROMM + f"/api/saves/{newest['id']}/content", headers={"Authorization": auth}), timeout=30) as r:
            return r.read()
    local(b"here 1")
    s, r = call(api, "POST", "/api/v1/debug/savesync?action=push", sync)
    check(s == 200 and r["sent"] == 1 and remote() == b"here 1", "a save sent to RomM as this device")
    other = romm("POST", "/api/devices", {"name": "Steam Deck", "platform": "linux", "client": "test", "allow_duplicate": True})["device_id"]
    time.sleep(1.1)
    s, _ = romm_upload(f"/api/saves?rom_id={rid}&emulator=fceumm&device_id={other}&overwrite=true", "Sync Test.srm", b"there 1")
    check(s in (200, 201), "the same save changed on another device")
    local(b"here 2")
    s, r = call(api, "POST", "/api/v1/debug/savesync?action=push", sync)
    check(s == 200 and r["error"] and len(r["conflicts"]) == 1 and remote() == b"there 1", "RomM refuses this device's copy: a conflict, nothing overwritten")
    c = r["conflicts"][0]
    check(c["name"] == "Sync Test.srm" and c["device"] == "Steam Deck" and c["here"] > 0 and c["there"] > 0, "the conflict names the other device and both dates")
    s, l = call(api, "GET", "/api/v1/saves/conflicts")
    check(s == 200 and len(l) == 1 and l[0]["rom_id"] == rid, "conflicts listed for the profile")
    s, r = call(api, "POST", "/api/v1/debug/savesync?action=pull", sync)
    check(s == 200 and len(r["conflicts"]) == 1, "asked again before the game starts")
    s, r = call(api, "POST", f"/api/v1/games/{rid}/saves", {"choices": {"Sync Test.srm": "there"}})
    with open(srm, "rb") as f:
        check(s == 200 and r["conflicts"] == [] and f.read() == b"there 1", "the other device's copy kept")
    archived = os.listdir(os.path.join(data_dir, "profiles", p1["id"], "archive", "saves"))
    check(any(a.startswith("Sync Test.srm.") for a in archived), "this device's copy archived")
    time.sleep(1.1)
    s, _ = romm_upload(f"/api/saves?rom_id={rid}&emulator=fceumm&device_id={other}&overwrite=true", "Sync Test.srm", b"there 2")
    local(b"here 3")
    s, r = call(api, "POST", "/api/v1/debug/savesync?action=pull", sync)
    check(s == 200 and len(r["conflicts"]) == 1, "a save changed on both sides before a game: asked")
    s, r = call(api, "POST", "/api/v1/debug/savesync?action=pull", {**sync, "choices": {"Sync Test.srm": "here"}})
    check(s == 200 and r["conflicts"] == [], "this device's copy chosen")
    s, r = call(api, "POST", "/api/v1/debug/savesync?action=push", sync)
    check(s == 200 and r["sent"] == 1 and remote() == b"here 3", "this device's copy replaces RomM's after the game")
    archived = os.listdir(os.path.join(data_dir, "profiles", p1["id"], "archive", "saves"))
    check(any(".romm." in a for a in archived), "RomM's copy archived here first")
    check(me["paired"], "the profile's device known to RomM")

    print("One save for the versions of a game, on two devices")
    v_ids = {x["fs_name"]: x["id"] for x in romm("GET", "/api/roms?limit=200")["items"]}
    v_europe, v_usa, v_japan = "Crystal Knights (Europe) (En,Fr,De)", "Crystal Knights (USA)", "Crystal Knights (Japan) (Rev 1)"
    def v_sync(n):
        return {"rom_id": v_ids[n + ".nes"], "system": "nes", "program": "retroarch", "emulator": "fceumm", "rom": n + ".nes"}
    def v_step(action, n, choices=None):
        s, r = call(api, "POST", f"/api/v1/debug/savesync?action={action}", {**v_sync(n), "choices": choices})
        assert s == 200, (action, n, s, r)
        return r
    def v_file(n):
        return os.path.join(data_dir, "profiles", p1["id"], "saves", "nes", n + ".srm")
    def v_here(n):
        try:
            with open(v_file(n), "rb") as f:
                return f.read()
        except FileNotFoundError:
            return None
    def v_played(n, content):
        with open(v_file(n), "wb") as f:
            f.write(content)
        time.sleep(1.1)
        return v_step("end", n)
    def v_there(n):
        return [x for x in romm("GET", f"/api/saves?rom_id={v_ids[n + '.nes']}") if x["file_name"] == n + ".srm"]
    def v_elsewhere(n, content):
        time.sleep(1.1)
        s, _ = romm_upload(f"/api/saves?rom_id={v_ids[n + '.nes']}&emulator=fceumm&device_id={other}&overwrite=true", n + ".srm", content)
        assert s in (200, 201), s
        time.sleep(1.1)
    v_step("start", v_europe)
    r = v_played(v_europe, b"one badge")
    check(r["sent"] == 1, "a first version played: its save goes to RomM")
    r = v_step("start", v_usa)
    check(r["given"] and v_here(v_usa) == b"one badge", "another version with a language in common goes on from it")
    r = v_step("end", v_usa)
    check(r["sent"] == 0 and v_there(v_usa) == [], "not played on: nothing sent for it")
    v_step("start", v_japan)
    check(v_here(v_japan) is None, "a version with no language in common starts without it")
    v_step("start", v_usa)
    r = v_played(v_usa, b"two badges")
    check(r["sent"] == 1 and len(v_there(v_usa)) == 1, "played on: sent as that version's")
    v_step("start", v_europe)
    check(v_here(v_europe) == b"two badges", "the first version goes on from the second's")
    v_step("end", v_europe)
    v_elsewhere(v_europe, b"three badges")
    v_step("start", v_usa)
    check(v_here(v_usa) == b"three badges", "played on another device meanwhile: its save goes on here, in the other version")
    v_elsewhere(v_europe, b"four badges")
    r = v_played(v_usa, b"another way")
    check(not r["sent"] and r["error"] and len(v_there(v_usa)) == 1, f"both devices went on apart: nothing is sent over the other's ({r['error']})")
    r = v_step("start", v_usa)
    check(len(r["conflicts"]) == 1 and v_here(v_usa) == b"another way", "asked before the next game, nothing replaced")
    r = v_step("start", v_usa, {r["conflicts"][0]["name"]: "there"})
    check(r["conflicts"] == [] and v_here(v_usa) == b"four badges", "the other device's chosen: it goes on from there")
    s, h = call(api, "GET", f"/api/v1/games/{v_ids[v_usa + '.nes']}/savecopies")
    check(s == 200 and h["versions"] == 2 and len(h["copies"]) >= 5, "every save is in the game's list")
    v_step("end", v_usa)

    print("Play time and screenshots on RomM")
    shots = os.path.join(data_dir, "profiles", p1["id"], "screenshots", "retroarch")
    os.makedirs(shots, exist_ok=True)
    png = base64.b64decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==")
    with open(os.path.join(shots, "Sync Test-251201-120000.png"), "wb") as f:
        f.write(png)
    def sessions():
        return romm("GET", f"/api/play-sessions?rom_id={rid}&limit=100")
    known = {x["id"] for x in sessions()}  # a RomM used before keeps older runs' sessions and pictures
    old_shots = {x["id"] for x in romm("GET", f"/api/roms/{rid}")["user_screenshots"]}
    before = len(known)
    s, r = call(api, "POST", "/api/v1/debug/playlog", {"rom_id": rid, "program": "retroarch", "seconds": 600})
    check(s == 200 and shots in r["screenshot_dirs"], "RetroArch's screenshots looked for in the profile's folder")
    new = wait(lambda: [x for x in sessions() if x["id"] not in known and x["duration_ms"] == 600000] or None, 30, "play session on RomM")
    borne_devices = [d["id"] for d in romm("GET", "/api/devices") if d.get("client") == "borne"]
    check(len(new) == 1 and new[0].get("device_id") in borne_devices, "a game's play time sent to RomM as this device")
    gallery = wait(lambda: [x for x in romm("GET", f"/api/roms/{rid}")["user_screenshots"] if x["id"] not in old_shots and x["file_name"].startswith("borne-")] or None, 30, "screenshot in RomM's gallery")
    check(len(gallery) == 1 and gallery[0]["file_name"].endswith("Sync Test-251201-120000.png"), "the screenshot taken during the game in the account's gallery for it")
    pending = os.path.join(data_dir, "profiles", p1["id"], "screenshots", "pending")
    wait(lambda: not os.path.exists(os.path.join(pending, str(rid))), 10, "pending screenshots cleared")
    check(True, "nothing left waiting once RomM has it")
    call(api, "POST", "/api/v1/debug/playlog", {"rom_id": rid, "program": "retroarch", "seconds": 5})
    time.sleep(2)
    check(len(sessions()) == before + 1, "a session of a few seconds is not sent")
    s, st = call(api, "POST", "/api/v1/settings", {"share_play": False})
    check(s == 200 and st["share_play"] is False, "play time and screenshots can be kept on this device")
    with open(os.path.join(shots, "later.png"), "wb") as f:
        f.write(png)
    call(api, "POST", "/api/v1/debug/playlog", {"rom_id": rid, "program": "retroarch", "seconds": 300})
    time.sleep(2)
    check(len(sessions()) == before + 1 and not os.path.exists(os.path.join(pending, str(rid))), "nothing sent while it is off")
    call(api, "POST", "/api/v1/settings", {"share_play": True})

    print("Second profile")
    s, p2 = call(api, "POST", "/api/v1/profiles", {"name": "Guest"})
    pair(api, p2["id"], USER2, PWD2)
    profiles = call(api, "GET", "/api/v1/profiles")[1]
    check(len(profiles) == 2 and all(p["paired"] for p in profiles), "two profiles paired with two RomM accounts")
    s, _ = call(api, "POST", f"/api/v1/profiles/{p2['id']}/activate")
    st = call(api, "GET", "/api/v1/status")[1]
    check(st["active_profile"]["romm_user"] == USER2, "active profile switch")
    s, _ = call(api, "POST", f"/api/v1/games/{fr['rom_id']}/prefs", {"version": japan["rom_id"]})
    call(api, "POST", f"/api/v1/profiles/{p1['id']}/activate")
    check(crystal("fr")["rom_id"] != japan["rom_id"], "version choices are per profile")
    call(api, "POST", f"/api/v1/profiles/{p2['id']}/activate")
    devices = romm("GET", "/api/devices")
    check(any(d.get("client") == "borne" for d in devices), "Borne device registered in RomM")

    print("Child profile")
    s, _ = call(api, "PUT", f"/api/v1/profiles/{p2['id']}/kid", {"max_age": 7, "unrated": False})
    check(s == 400, "a child profile needs a parent code first")
    s, _ = call(api, "POST", "/api/v1/parent-code", {"code": "up,up,a"})
    check(s == 400, "a parent code is at least four buttons")
    s, r = call(api, "POST", "/api/v1/parent-code", {"code": "up,up,down,a"})
    check(s == 200 and call(api, "GET", "/api/v1/parent-code")[1]["set"], "parent code set")
    s, _ = call(api, "PUT", f"/api/v1/profiles/{p2['id']}/kid", {"max_age": 7, "unrated": False})
    check(s == 403, "changing a child profile asks the parent code")
    s, kid = call(api, "PUT", f"/api/v1/profiles/{p2['id']}/kid", {"max_age": 7, "unrated": False, "code": "up,up,down,a"})
    check(s == 200 and kid["kid"]["max_age"] == 7, "profile set for a child up to 7")
    call(api, "POST", f"/api/v1/profiles/{p2['id']}/activate")
    lib_kid = call(api, "GET", "/api/v1/library")[1]
    check(lib_kid == [], "unrated games hidden from the child profile")
    s, _ = call(api, "GET", f"/api/v1/games/{fr['rom_id']}")
    check(s == 404, "a hidden game's page is not served")
    s, _ = call(api, "POST", f"/api/v1/games/{fr['rom_id']}/play")
    check(s == 403, "a hidden game cannot be started")
    call(api, "PUT", f"/api/v1/profiles/{p2['id']}/kid", {"max_age": 7, "unrated": True, "code": "up,up,down,a"})
    check(len(call(api, "GET", "/api/v1/library")[1]) == 31, "unrated games shown when allowed")
    s, _ = call(api, "POST", f"/api/v1/profiles/{p1['id']}/activate")
    check(s == 403 and call(api, "GET", "/api/v1/status")[1]["active_profile"]["id"] == p2["id"], "leaving the child profile asks the parent code")
    s, _ = call(api, "POST", f"/api/v1/profiles/{p1['id']}/activate", {"code": "down,down,down,down"})
    check(s == 403, "a wrong code keeps the child profile")
    s, _ = call(api, "POST", f"/api/v1/profiles/{p1['id']}/activate", {"code": "up,up,down,a"})
    check(s == 200, "the parent code leaves it")
    s, p = call(api, "PUT", f"/api/v1/profiles/{p2['id']}/kid", {"max_age": None, "code": "up,up,down,a"})
    check(s == 200 and p["kid"] is None, "child profile turned off")

    print("RetroAchievements")
    s, _ = call(api, "POST", "/api/v1/retroachievements", {"user": "player"})
    check(s == 400, "a RetroAchievements account needs its password")
    s, r = call(api, "POST", "/api/v1/retroachievements", {"user": "player", "password": "secret", "hardcore": True})
    check(s == 200 and r["account"] == {"user": "player", "hardcore": True} and "secret" not in json.dumps(r), "RetroAchievements account kept, its password never answered")
    s, r = call(api, "GET", f"/api/v1/games/{fr['rom_id']}/achievements")
    check(s == 404, "a game RomM lists no achievements for has none")
    s, r = call(api, "POST", "/api/v1/retroachievements", {"user": ""})
    check(s == 200 and r["account"] is None, "RetroAchievements account forgotten")

    print("Compatibility")
    s, g = call(api, "GET", f"/api/v1/games/{fr['rom_id']}")
    c = g["compat"]
    check(s == 200 and c["level"] in ("met", "documented", "known_issue", "missing", "impossible") and c["rules_version"] >= 1, "a game's compatibility here, with Borne's rules version")
    s, r = call(api, "POST", f"/api/v1/games/{fr['rom_id']}/report", {"outcome": "works"})
    rep = [i for i in r["compat"]["items"] if i["code"] == "report"]
    check(s == 200 and rep and rep[0]["report"]["outcome"] == "works", "the player says it works here")
    s, r = call(api, "POST", f"/api/v1/games/{fr['rom_id']}/report", {"outcome": None})
    check(s == 200 and not [i for i in r["compat"]["items"] if i["code"] == "report"], "and takes it back")

    print("Signing in with a password")
    s, acc = call(api, "GET", "/api/v1/romm/accounts")
    check(s == 200 and acc["accounts"] is None, "no account list while no profile signed in with a password")
    s, e = call(api, "POST", "/api/v1/profiles/login", {"username": USER2, "password": "wrong"})
    check(s == 401 and "password" in e["error"], "wrong password refused")
    check(len(call(api, "GET", "/api/v1/profiles")[1]) == 2, "no profile left behind by a refused sign-in")
    s, p = call(api, "POST", "/api/v1/profiles/login", {"username": ADMIN, "password": PWD})
    check(s == 200 and p["id"] == p1["id"] and p["paired"], "signing in again with the password keeps the account's profile")
    s, acc = call(api, "GET", "/api/v1/romm/accounts")
    names = {a["username"]: a for a in (acc["accounts"] or [])}
    version = tuple(int(x) for x in re.findall(r"\d+", romm("GET", "/api/heartbeat")["SYSTEM"]["VERSION"])[:2])
    if version < (5, 5):
        check(ADMIN in names and USER2 in names and names[ADMIN]["profile"] == p1["id"], "an administrator's profile lists the server's accounts")
    else:
        check(acc["accounts"] is None, "RomM 5.5 lets no device list its accounts: the name is typed")
    call(api, "DELETE", f"/api/v1/profiles/{p2['id']}")
    s, p = call(api, "POST", "/api/v1/profiles/login", {"username": USER2, "password": PWD2})
    check(s == 200 and p["paired"] and p["romm_user"] == USER2, "a profile added by picking the account and typing its password")
    p2 = p
    call(api, "POST", f"/api/v1/profiles/{p2['id']}/activate")

    print("Game details and media")
    rid = call(api, "GET", "/api/v1/library")[1][0]["rom_id"]
    s, f = call(api, "GET", f"/api/v1/games/{rid}/facts?lang=fr")
    check(s == 200 and f["facts"] is None and "screenshots" in f and "companies" in f, "game details come from RomM only")
    s, _ = call(api, "GET", f"/api/v1/games/{rid}/art/../../etc")
    check(s in (400, 404), "unknown art kind refused")
    s, _ = call(api, "GET", f"/api/v1/games/{rid}/art/side")
    check(s in (200, 404), "case spine served or reported missing")
    s, rep = call(api, "GET", "/api/v1/media/report")
    check(s == 200 and set(rep["kinds"]) == {"front", "side", "back", "physical", "logo"} and rep["platforms"], "media report per console")
    s, st = call(api, "GET", "/api/v1/screenscraper")
    check(s == 200 and "developer_access" in st and "password" not in json.dumps(st), "ScreenScraper status exposes no secret")
    if not st["developer_access"]:
        s, e = call(api, "POST", "/api/v1/screenscraper", {"user": "u", "password": "p"})
        check(s == 400 and "developer access" in e.get("error", ""), "ScreenScraper refused plainly without developer access")
    s, _ = call(api, "POST", "/api/v1/screenscraper", {"user": "", "password": ""})
    check(s == 400, "ScreenScraper account needs a user and a password")
    s, em = call(api, "GET", "/api/v1/emulators")
    check(s == 200 and {"retroarch", "dolphin", "pcsx2"} <= {e["id"] for e in em["programs"]} and not em["session"]["running"],
          "emulators listed, no game running")
    nes = [c for c in em["consoles"] if c["slug"] == "nes"]
    check(nes and nes[0]["chosen"] == "mesen" and len(nes[0]["choices"]) >= 2, "a choice of emulators per console, the first one by default")
    s, e = call(api, "POST", "/api/v1/consoles/nes/emulator", {"engine": "unknown"})
    check(s == 400, "an emulator unknown for the console refused")
    s, pl = call(api, "GET", "/api/v1/platforms")
    check(s == 200 and all("art_kinds" in p for p in pl), "consoles listed with their images")
    s, _ = call(api, "GET", "/api/v1/systems/nes/art/nothing")
    check(s == 404, "a missing console image reported plainly")
    s, sf = call(api, "GET", "/api/v1/system-files")
    check(s == 200 and any(c["slug"] == "switch" and any(i["id"] == "prod-keys" for i in c["items"]) for c in sf["consoles"]),
          "system files listed per console of the library")
    s, e = call(api, "POST", "/api/v1/system-files/switch/prod-keys", {"url": "file:///etc/passwd"})
    check(s == 400, "a system file link must be http or https")
    s, e = call(api, "POST", "/api/v1/system-files/switch/prod-keys", {"path": "relative/prod.keys"})
    check(s == 400, "a system file path must be an existing absolute file")
    s, rc = call(api, "GET", "/api/v1/system-files/switch/romm")
    check(s == 200 and isinstance(rc.get("prod-keys"), list), "RomM's firmware offered per system file")
    s, e = call(api, "POST", "/api/v1/system-files/switch/prod-keys", {"romm": 999999})
    check(s == 400, "a RomM file that does not fit refused")
    s, e = call(api, "POST", "/api/v1/system-files/switch/nothing", {"path": "/etc/hostname"})
    check(s == 400, "an unknown system file refused")
    s, dv = call(api, "GET", "/api/v1/display")
    check(s == 200 and dv["global"]["aspect"] in ("auto", "4:3", "16:9", "stretch"), "display settings for all games")
    s, e = call(api, "POST", "/api/v1/display", {"key": "aspect", "value": "21:9"})
    check(s == 400, "an unknown display value refused")
    s, cd = call(api, "POST", "/api/v1/display", {"console": "nes", "key": "smooth", "value": "crt"})
    check(s == 200 and cd["own"].get("smooth") == "crt" and cd["effective"]["smooth"] == "crt", "a console's own display setting")
    s, cd = call(api, "POST", "/api/v1/display", {"console": "nes", "key": "smooth", "value": "default"})
    check(s == 200 and "smooth" not in cd["own"], "a console's setting back to the one for all games")
    s, gd = call(api, "POST", f"/api/v1/games/{rid}/display", {"key": "upscale", "value": "3"})
    check(s == 200 and gd["effective"]["upscale"] == "3" and gd["own"]["upscale"] == "3", "a game's own display setting")
    s, gd = call(api, "POST", f"/api/v1/games/{rid}/display", {"key": "upscale", "value": "default"})
    check(s == 200 and "upscale" not in gd["own"], "a game's own setting back to the one for all games")
    s, eo = call(api, "GET", f"/api/v1/games/{rid}/emuoptions")
    check(s == 200 and isinstance(eo.get("options"), list), "a game's emulator options listed")
    if eo.get("options"):
        o = eo["options"][0]
        other = [v for v in o["values"] if v != o["default"]][0]
        s, eo2 = call(api, "POST", f"/api/v1/games/{rid}/emuoptions", {"key": o["key"], "value": other})
        mine = next(x for x in eo2["options"] if x["key"] == o["key"])
        check(s == 200 and mine["own"] and mine["value"] == other, "a game's own emulator option")
        s, e = call(api, "POST", f"/api/v1/games/{rid}/emuoptions", {"key": o["key"], "value": "nonsense"})
        check(s == 400, "an unknown emulator option value refused")
        s, eo2 = call(api, "POST", f"/api/v1/games/{rid}/emuoptions", {"key": o["key"], "value": "default"})
        mine = next(x for x in eo2["options"] if x["key"] == o["key"])
        check(s == 200 and not mine["own"] and mine["value"] == o["default"], "a game's emulator option back to the default")
    s, e = call(api, "POST", "/api/v1/games/999999/play", {})
    check(s == 400 and "unknown game" in e.get("error", ""), "playing an unknown game refused")
    s, e = call(api, "POST", "/api/v1/emulators/dolphin/path", {"path": "relative/dolphin"})
    check(s == 400, "an emulator path must be an absolute program")
    s, e = call(api, "POST", "/api/v1/session/stop", {})
    check(s == 200 and e["stopped"] is False, "nothing to stop when no game runs")
    s, e = call(api, "POST", "/api/v1/games/999999/gameplay", {})
    check(s == 404, "gameplay video of an unknown game refused")
    s, e = call(api, "POST", f"/api/v1/games/{rid}/gameplay", {})
    check((s == 200 and e["path"].endswith((".mp4", ".webm", ".mkv", ".m4v"))) or (s == 404 and "trailer" in e.get("error", "")),
          "gameplay video served (ScreenScraper, else the trailer) or reported missing")
    s, _ = call(api, "GET", f"/api/v1/games/{rid}/screenshots/9")
    check(s == 400, "screenshot index out of range refused")

    print("Diagnostics")
    s, rep = call(api, "POST", "/api/v1/diagnostic-report")
    check(s == 200 and rep["paths"], "diagnostic report exported")
    with open(rep["paths"][0], encoding="utf-8") as f:
        text = f.read()
    with open(secret_file, encoding="utf-8") as f:
        token = f.read().strip()
    check("RomM " in text and "--- log ---" in text and "synced" in text, "report holds versions and the log")
    check(token not in text and "rmm_" not in text and api.rsplit("/", 1)[-1] not in text, "report holds no token")
    with open(os.path.join(data_dir, "logs", "borne.log"), encoding="utf-8") as f:
        log = f.read()
    check(token not in log and api.rsplit("/", 1)[-1] not in log, "log file holds no token")

    lib_dir = os.environ.get("BORNE_IT_ROMM_LIBRARY")
    if lib_dir:
        # A server whose stored SHA-1 no longer matches what it serves (same size): Borne
        # downloads twice, gets identical bytes, keeps the game and says so in the log.
        print("Server hash differs from the served bytes")
        target = os.path.join(lib_dir, "genesis", "Hyper Rush (Japan).md")
        with open(target, "r+b") as f:
            f.seek(-1, 2); last = f.read(1); f.seek(-1, 2); f.write(bytes([last[0] ^ 0xFF]))
        try:
            hits = [g for g in call(api, "GET", "/api/v1/library?q=hyper%20rush")[1]]
            rid = hits[0]["rom_id"]
            call(api, "POST", f"/api/v1/games/{rid}/download")
            g = wait_download(api, rid)
            check(g["local_state"] == "local", "game kept when two downloads are identical")
            with open(os.path.join(data_dir, "logs", "borne.log"), encoding="utf-8") as f:
                check("two downloads are identical" in f.read(), "hash difference explained in the log")
        finally:
            with open(target, "r+b") as f:
                f.seek(-1, 2); f.write(last)

    print("Offline")
    core.send_signal(signal.SIGTERM); core.wait()
    env_offline = dict(env)
    # Make the server unreachable: point the database at a dead address.
    import sqlite3
    c = sqlite3.connect(os.path.join(data_dir, "state.db")); c.execute("UPDATE settings SET value='http://127.0.0.1:1' WHERE key='romm_url'"); c.commit(); c.close()
    env.pop("BORNE_DEBUG_INPUT")  # the tests' routes, closed in normal use
    core, api = start_core()
    time.sleep(2)
    s, _ = call(api, "POST", "/api/v1/debug/stick?x=1&y=0")
    check(s != 200, "debug input closed outside tests")
    lib = call(api, "GET", "/api/v1/library")[1]
    check(len(lib) == 31 and sum(g["local_state"] == "local" for g in lib) >= 2, "catalog and local games available offline")
    st = call(api, "GET", "/api/v1/status")[1]
    check(st["online"] is False, "offline state reported")

    print(f"\n{len(passed)} checks passed")
finally:
    try:
        core.send_signal(signal.SIGTERM)
    except Exception:
        pass
    # The mount exists on Linux only; fusermount3 is not there to unmount it elsewhere.
    if shutil.which("fusermount3"):
        subprocess.run(["fusermount3", "-u", "-z", os.path.join(data_dir, "mount")], capture_output=True)
    shutil.rmtree(data_dir, ignore_errors=True)
