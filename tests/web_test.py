#!/usr/bin/env python3
"""elements/scripts/web.py and the scripts that ask through it, against a server on this computer (no real
service is asked):  python3 tests/web_test.py   (exit 1 on a failure)

- get_json, text, post_json, request: the query, the body, the headers; every request names the app.
- A request without an agent is an error; an HTTP error and an answer that isn't JSON reach the caller.
- The scripts, run as the bar runs them (python3 -I): a departures provider's get() and post_json() (with
  its own headers), weather's get() with a contact, the map's places and style sheet module loaded,
  routes' polyline, the calendar setup's question to a CalDAV server (right and wrong password).
"""
import base64
import http.server
import json
import subprocess
import sys
import threading
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "elements" / "scripts"))
import web  # noqa: E402

asked = []
bad = 0


def check(what, ok, more=""):
    global bad
    bad += not ok
    print(("ok   " if ok else "FAIL ") + what + (f"  {more}" if more and not ok else ""))


class Server(http.server.BaseHTTPRequestHandler):
    def answer(self):
        body = self.rfile.read(int(self.headers.get("Content-Length") or 0)).decode()
        asked.append({"method": self.command, "path": self.path, "body": body, **{k.lower(): v for k, v in self.headers.items()}})
        code = 404 if "gone" in self.path else 200
        if self.command == "PROPFIND":
            code = 207 if self.headers.get("Authorization") == "Basic " + base64.b64encode(b"me:right").decode() else 401
        self.send_response(code)
        self.end_headers()
        self.wfile.write(b"<html>" if "html" in self.path else '{"å": 1}'.encode())
    do_GET = do_POST = do_PROPFIND = answer

    def log_message(self, *a):
        pass


def script(path, code):
    """code, with the script as `m`, in a Python of its own without an import path (-I)"""
    load = ("import importlib.util, sys; s = importlib.util.spec_from_file_location('m', sys.argv[1]); "
            "m = importlib.util.module_from_spec(s); s.loader.exec_module(m); U = sys.argv[2]\n")
    r = subprocess.run([sys.executable, "-I", "-c", load + code, str(ROOT / path), U], capture_output=True, text=True, timeout=30)
    return r.stdout.strip() or r.stderr[-400:]


def raises(kind, fn):
    try:
        fn()
    except kind:
        return True
    return False


server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Server)
threading.Thread(target=server.serve_forever, daemon=True).start()
U = f"http://127.0.0.1:{server.server_port}"

check("get_json: the answer", web.get_json(U + "/a", {"q": "å b"}, agent="me/1") == {"å": 1})
check("…its query and agent", asked[-1]["path"] == "/a?q=%C3%A5+b" and asked[-1]["user-agent"] == "me/1", asked[-1])
check("text: as it is", web.text(U + "/html", agent="me") == "<html>")
web.post_json(U + "/p", {"x": 1}, agent="me", headers={"X-Own": "y"})
check("post_json: the body and the headers", asked[-1]["method"] == "POST" and json.loads(asked[-1]["body"]) == {"x": 1}
      and asked[-1]["content-type"] == "application/json" and asked[-1]["x-own"] == "y", asked[-1])
check("no agent: an error", raises(TypeError, lambda: web.text(U)))
check("404: an OSError", raises(OSError, lambda: web.text(U + "/gone", agent="me")))
check("not JSON: a ValueError", raises(ValueError, lambda: web.get_json(U + "/html", agent="me")))

got = script("pills/departures/scripts/departures.py",
             "p = m.load('entur'); p.GRAPHQL = U + '/g'; p.query('q', {}); print(p.get(U + '/d', {'a': 1}, headers=p.CLIENT), p.polyline('_p~iF~ps|U')[0])")
check("departures: a provider's get, post_json and polyline", got == "{'å': 1} [38.5, -120.2]", got)
check("…both name the app, with the provider's header", [a["method"] for a in asked[-2:]] == ["POST", "GET"]
      and all("-departures/" in a["user-agent"] and a.get("et-client-name", "").endswith("-departures") for a in asked[-2:]), asked[-2:])
script("pills/weather/scripts/weather.py", "m.get(U + '/w', 'me@example.org')")
check("weather: the contact after the name", "-weather" in asked[-1]["user-agent"] and asked[-1]["user-agent"].endswith(" me@example.org"), asked[-1])
got = script("pills/atlas/scripts/atlas.py", "print(m.places.get(U + '/r', agent=m.AGENT), m.routes.get(U + '/r'), callable(m.mapstyle.recolour))")
check("the map: places, routes, its style", got == "{'å': 1} {'å': 1} True", got)
for word, want in (("right", "(True, '')"), ("wrong", "(False, 'wrong name or password')")):
    got = script("pills/calendar/scripts/setup.py", f"print(m.caldav_ok(U + '/', 'me', '{word}'))")
    check(f"the calendar setup: the {word} password", got == want and "-calendar" in asked[-1]["user-agent"], got)

print("all passed" if not bad else f"{bad} failed")
sys.exit(1 if bad else 0)
