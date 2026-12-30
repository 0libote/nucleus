import base64
import http.client
import secrets
import time
from http.cookies import SimpleCookie
from http.server import BaseHTTPRequestHandler, HTTPServer
from pathlib import Path
from urllib.parse import parse_qs

TTL = 12 * 3600
COOKIE = "__Host-nucleus"
sessions = {}
page = Path(__file__).with_name("login.html").read_text()
script = Path(__file__).with_name("session.js").read_text()


def verify(username, password):
    if not username or not password or ":" in username or "\0" in username + password:
        return False
    token = base64.b64encode(f"{username}:{password}".encode()).decode()
    conn = http.client.HTTPConnection("127.0.0.1", 7579, timeout=3)
    try:
        conn.request("GET", "/verify", headers={"Authorization": "Basic " + token})
        return conn.getresponse().status == 200
    finally:
        conn.close()


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def reply(self, status, body="", *, token=None, redirect=None, mime="text/html"):
        data = body.encode()
        self.send_response(status)
        self.send_header("Cache-Control", "no-store")
        self.send_header("Content-Type", mime + "; charset=utf-8")
        self.send_header("Content-Length", str(len(data)))
        self.send_header("X-Content-Type-Options", "nosniff")
        self.send_header("Content-Security-Policy", "default-src 'none'; script-src 'self'; img-src 'self'; style-src 'unsafe-inline'; form-action 'self'; frame-ancestors 'none'; base-uri 'none'")
        if token is not None:
            self.send_header("Set-Cookie", f"{COOKIE}={token}; Max-Age={TTL if token else 0}; Path=/; Secure; HttpOnly; SameSite=Strict")
        if redirect:
            self.send_header("Location", redirect)
        self.end_headers()
        self.wfile.write(data)

    def session(self):
        cookie = SimpleCookie(self.headers.get("Cookie", "")).get(COOKIE)
        return cookie.value if cookie else ""

    def do_GET(self):
        if self.path == "/check":
            return self.reply(204 if sessions.get(self.session(), 0) > time.monotonic() else 401)
        if self.path == "/session.js":
            return self.reply(200, script, mime="text/javascript")
        if self.path in ("/login", "/login?next=uptime"):
            return self.reply(200, page)
        self.reply(404)

    def do_POST(self):
        # nginx verifies the exact Origin. Require it for browser form submissions.
        if not self.headers.get("Origin"):
            return self.reply(403)
        if self.path == "/logout":
            sessions.pop(self.session(), None)
            return self.reply(303, token="", redirect="/login")
        if self.path not in ("/login", "/login?next=uptime"):
            return self.reply(404)
        if self.headers.get_content_type() != "application/x-www-form-urlencoded":
            return self.reply(415)
        try:
            length = int(self.headers.get("Content-Length", "0"))
            if not 0 < length <= 4096:
                return self.reply(400)
            fields = parse_qs(self.rfile.read(length).decode(), max_num_fields=2)
            valid = verify(fields["username"][0], fields["password"][0])
        except (ValueError, KeyError):
            return self.reply(400)
        except (OSError, http.client.HTTPException):
            return self.reply(503)
        if not valid:
            return self.reply(401, page.replace("<!--error-->", "Check your username and password."))
        now = time.monotonic()
        sessions.pop(self.session(), None)
        for key in list(sessions):
            if sessions[key] <= now:
                del sessions[key]
        if len(sessions) >= 256:
            del sessions[next(iter(sessions))]
        token = secrets.token_urlsafe(32)
        sessions[token] = now + TTL
        self.reply(303, token=token, redirect="/uptime" if "?" in self.path else "/")


if __name__ == "__main__":
    HTTPServer(("127.0.0.1", 7578), Handler).serve_forever()
