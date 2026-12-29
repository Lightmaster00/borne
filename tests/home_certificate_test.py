#!/usr/bin/env python3
"""A RomM whose certificate is signed at home (Caddy's `tls internal`, one's own authority): refused,
then trusted with the authority's file found on the computer, and still so after a restart.

Usage: home_certificate_test.py <core binary>
"""
import http.server
import json
import os
import re
import ssl
import subprocess
import sys
import tempfile
import threading
import time
import urllib.error
import urllib.request

CORE = os.path.abspath(sys.argv[1])


class RomM(http.server.BaseHTTPRequestHandler):
    def log_message(self, *a):
        pass

    def answer(self, v, code=200):
        b = json.dumps(v).encode()
        self.send_response(code)
        self.send_header("Content-Length", str(len(b)))
        self.end_headers()
        self.wfile.write(b)

    def do_GET(self):
        self.answer({"SYSTEM": {"VERSION": "5.5.2"}})

    def do_POST(self):
        self.rfile.read(int(self.headers.get("Content-Length", 0)))
        self.answer({"device_code": "d", "user_code": "ABCD", "verification_path_complete": "/p", "expires_in": 600, "interval": 5}, 201)


def openssl(d, *args):
    subprocess.run(["openssl", *args], cwd=d, check=True, capture_output=True)


def authority(d, name):
    openssl(d, "req", "-x509", "-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:P-256", "-nodes", "-days", "30",
            "-keyout", f"{name}.key", "-out", f"{name}.crt", "-subj", f"/CN={name}")


def serve(d):
    """The server on localhost, its certificate signed by `ours`."""
    openssl(d, "req", "-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:P-256", "-nodes",
            "-keyout", "site.key", "-out", "site.csr", "-subj", "/CN=localhost")
    with open(os.path.join(d, "ext"), "w") as f:
        f.write("subjectAltName=DNS:localhost\nbasicConstraints=CA:FALSE\n")
    openssl(d, "x509", "-req", "-in", "site.csr", "-CA", "ours.crt", "-CAkey", "ours.key", "-CAcreateserial",
            "-days", "30", "-extfile", "ext", "-out", "site.crt")
    tls = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    tls.load_cert_chain(os.path.join(d, "site.crt"), os.path.join(d, "site.key"))
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), RomM)
    server.socket = tls.wrap_socket(server.socket, server_side=True)
    server.daemon_threads = True
    threading.Thread(target=server.serve_forever, daemon=True).start()
    return f"https://localhost:{server.server_port}"


def main():
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as d:
        for name in ("ours", "other"):
            authority(d, name)
        url = serve(d)
        home = os.path.join(d, "home")
        os.makedirs(os.path.join(home, "Downloads"))
        for name in ("ours", "other"):
            with open(os.path.join(d, f"{name}.crt"), "rb") as f, open(os.path.join(home, "Downloads", f"{name}.crt"), "wb") as t:
                t.write(f.read())
        env = {k: v for k, v in os.environ.items() if "proxy" not in k.lower()}
        env.update(HOME=home, BORNE_DATA_DIR=os.path.join(d, "data"), LANG="C.UTF-8")
        opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))

        def borne():
            p = subprocess.Popen([CORE, "--no-ui"], env=env, stderr=subprocess.PIPE, text=True)
            for line in p.stderr:
                m = re.search(r"API (http://\S+)", line)
                if m:
                    threading.Thread(target=lambda: [None for _ in p.stderr], daemon=True).start()
                    return p, m[1]
            sys.exit("Borne did not start")

        def call(api, method, path, body=None):
            r = urllib.request.Request(api + path, data=None if body is None else json.dumps(body).encode(), method=method,
                                       headers={"Content-Type": "application/json"})
            try:
                with opener.open(r, timeout=30) as a:
                    return a.status, json.loads(a.read())
            except urllib.error.HTTPError as e:
                return e.code, json.loads(e.read())

        def check(what, ok, seen):
            if not ok:
                sys.exit(f"FAILED: {what} ({seen})")
            print(f"ok: {what}")

        p, api = borne()
        try:
            r = call(api, "POST", "/api/v1/server", {"url": url})
            check("not known: refused", r[0] == 502 and "certificate is not trusted" in r[1]["error"], r)
            r = call(api, "GET", "/api/v1/server/certificates")
            files = {c["name"]: c["path"] for c in r[1]["certificates"]}
            check("the files in Downloads are found", sorted(files) == ["other.crt", "ours.crt"], r)
            r = call(api, "POST", "/api/v1/server", {"url": url, "certificate": files["other.crt"]})
            check("another authority: refused", r[0] == 502 and "not the one" in r[1]["error"], r)
            r = call(api, "POST", "/api/v1/server", {"url": url, "certificate": files["ours.crt"]})
            check("its own: connected", r == (200, {"url": url, "version": "5.5.2"}), r)
            for f in files.values():
                os.remove(f)
            p.kill()
            p.wait()
            p, api = borne()
            who = call(api, "POST", "/api/v1/profiles", {"name": "Light"})[1]["id"]
            r = call(api, "POST", f"/api/v1/profiles/{who}/pair", {})
            check("after a restart, the file gone: still trusted", r[0] == 200 and r[1]["user_code"] == "ABCD", r)
            r = call(api, "POST", "/api/v1/server", {"url": url})
            check("the address given again: connected", r[0] == 200, r)
        finally:
            p.kill()
            time.sleep(0.2)
            subprocess.run(["fusermount3", "-u", "-z", os.path.join(d, "data", "mount")], capture_output=True)
    print("home certificate: ok")


main()
