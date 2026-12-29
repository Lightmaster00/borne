#!/usr/bin/env python3
"""Downloads with Borne closed, from end to end, against a small server that answers like RomM:
a download started in Borne goes on once it is closed, Borne takes it back when it opens, it
survives a server that is away, and the background process ends when asked.

Usage: background_test.py <core binary>
"""
import hashlib
import http.server
import json
import os
import re
import signal
import sqlite3
import subprocess
import sys
import tempfile
import threading
import time
import urllib.request

CORE = os.path.abspath(sys.argv[1])
SIZE = 24 << 20
RATE = 2 << 20                     # bytes per second
BODY = hashlib.sha256(b"borne").digest() * (SIZE // 32)
SHA1 = hashlib.sha1(BODY).hexdigest()
ranges = []                        # where each request for the file started
away = threading.Event()           # the server is not there


class RomM(http.server.BaseHTTPRequestHandler):
    def log_message(self, *a):
        pass

    def answer(self, v):
        b = json.dumps(v).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(b)))
        self.end_headers()
        self.wfile.write(b)

    def do_GET(self):
        if away.is_set():
            self.close_connection = True
            return
        path = self.path.split("?")[0]
        if path == "/api/heartbeat":
            return self.answer({"SYSTEM": {"VERSION": "5.5.2"}})
        m = re.match(r"/api/roms/(\d+)$", path)
        if m:
            return self.answer({"id": int(m[1]), "fs_name": "Game.iso", "fs_path": "roms/ps2", "files": [
                {"id": 1, "file_name": "Game.iso", "file_path": "roms/ps2", "full_path": "roms/ps2/Game.iso",
                 "file_size_bytes": SIZE, "sha1_hash": SHA1}]})
        if "/files/content/" in path:
            r = re.match(r"bytes=(\d+)-", self.headers.get("Range", ""))
            at = int(r[1]) if r else 0
            ranges.append(at)
            self.send_response(206 if r else 200)
            if r:
                self.send_header("Content-Range", f"bytes {at}-{SIZE - 1}/{SIZE}")
            self.send_header("Content-Length", str(SIZE - at))
            self.end_headers()
            step = 64 << 10
            try:
                while at < SIZE and not away.is_set():
                    self.wfile.write(BODY[at:at + step])
                    at += step
                    time.sleep(step / RATE)
            except OSError:
                pass
            self.close_connection = True
            return
        self.send_error(404)


def main():
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), RomM)
    server.daemon_threads = True
    threading.Thread(target=server.serve_forever, daemon=True).start()
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as data:
        env = dict(os.environ, BORNE_DATA_DIR=data, HOME=data, LANG="C.UTF-8")
        for k in ("http_proxy", "https_proxy", "HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY", "all_proxy"):
            env.pop(k, None)
        opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))

        def borne():
            p = subprocess.Popen([CORE, "--no-ui"], env=env, stderr=subprocess.PIPE, text=True)
            end = time.time() + 20
            while time.time() < end:
                m = re.search(r"API (http://\S+)", p.stderr.readline())
                if m:
                    threading.Thread(target=lambda: [None for _ in p.stderr], daemon=True).start()
                    return p, m[1]
            p.kill()
            sys.exit("Borne did not start")

        def close(p):
            p.send_signal(signal.SIGKILL)      # as Steam may; an ordinary end is no different here
            p.wait()

        def row():
            c = sqlite3.connect(os.path.join(data, "state.db"), timeout=10)
            r = c.execute("SELECT state, received, error FROM downloads ORDER BY id DESC LIMIT 1").fetchone()
            c.close()
            return r

        def until(what, test, wait=25):
            end = time.time() + wait
            while time.time() < end:
                if test():
                    print(f"ok: {what}")
                    return
                time.sleep(0.1)
            log = os.path.join(data, "logs", "borne.log")
            print(open(log, errors="replace").read()[-4000:] if os.path.exists(log) else "no log")
            sys.exit(f"FAILED: {what} (download {row()}, ranges {ranges})")

        def workers():
            out = subprocess.run(["ps", "-eo", "ppid,args"], capture_output=True, text=True).stdout
            return [l for l in out.splitlines() if CORE in l and "--background-worker" in l]

        # The schema, then one game and a paired profile.
        p, _ = borne()
        close(p)
        c = sqlite3.connect(os.path.join(data, "state.db"))
        c.execute("INSERT INTO platforms(id, slug, fs_slug, name) VALUES (1, 'ps2', 'ps2', 'PlayStation 2')")
        for rom in (1, 2):
            c.execute("INSERT INTO games(rom_id, platform_id, platform_slug, platform_name, name, sort_key, fs_name, fs_size)"
                      " VALUES (?, 1, 'ps2', 'PlayStation 2', 'Game', 'game', 'Game.iso', ?)", (rom, SIZE))
        c.execute("INSERT INTO profiles(id, name, romm_user, paired, created_at) VALUES ('p1', 'Light', 'light', 1, 0)")
        c.execute("INSERT OR REPLACE INTO settings VALUES ('romm_url', ?)", (f"http://127.0.0.1:{server.server_port}",))
        c.execute("INSERT OR REPLACE INTO settings VALUES ('active_profile', 'p1')")
        c.commit()
        c.close()
        os.makedirs(os.path.join(data, "secrets"), exist_ok=True)
        open(os.path.join(data, "secrets", "p1.token"), "w").write("rmm_test")

        resident = subprocess.Popen([CORE, "--background"], env=env, stderr=subprocess.DEVNULL)
        try:
            p, api = borne()
            time.sleep(1.5)
            if workers():
                sys.exit("FAILED: a worker runs beside Borne")
            opener.open(urllib.request.Request(api + "/api/v1/games/1/download", data=b"{}", method="POST",
                                               headers={"Content-Type": "application/json"}), timeout=10).read()
            until("the download starts in Borne", lambda: (row() or ("", 0))[1] > 3 << 20)   # past its write buffer
            close(p)
            before = len(ranges)
            until("it goes on with Borne closed, from where it was", lambda: len(ranges) > before and ranges[-1] > 0)
            p, api = borne()
            until("Borne takes it back", lambda: not workers() and len(ranges) > before + 1 and ranges[-1] >= ranges[-2])
            time.sleep(1.5)
            close(p)
            # The server goes away: the download fails, and is asked again once it is back.
            until("the background has it again", lambda: bool(workers()) and row()[0] == "downloading")
            away.set()
            # (Half a minute of trying again by itself first.)
            until("the server away, it fails", lambda: row()[0] == "failed", 60)
            time.sleep(1)
            away.clear()
            until("it goes on by itself, to the end", lambda: row()[0] == "done", 90)
            until("nothing left: the worker ends", lambda: not workers())
            found = [os.path.join(d, f) for d, _, fs in os.walk(os.path.join(data, "library")) for f in fs if f == "Game.iso"]
            if len(found) != 1 or hashlib.sha1(open(found[0], "rb").read()).hexdigest() != SHA1:
                sys.exit(f"FAILED: the game is not whole ({found})")
            print("ok: the game is whole")
            open(os.path.join(data, "run", "stop"), "w").close()
            until("asked to stop, the background process ends", lambda: resident.poll() is not None, 10)
        finally:
            for x in (p, resident):
                if x.poll() is None:
                    x.kill()
            subprocess.run(["fusermount3", "-u", "-z", os.path.join(data, "mount")], capture_output=True)
    print("background downloads: ok")


main()
