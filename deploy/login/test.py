"""Exercise the production site against an isolated loopback echo backend."""
import base64
import http.client
import shutil
import secrets
import socket
import ssl
import subprocess
import sys
import tempfile
import time
from contextlib import contextmanager
from pathlib import Path


@contextmanager
def server(directory, port, *args):
    process = subprocess.Popen(args, cwd=directory)
    try:
        for _ in range(100):
            if process.poll() is not None:
                raise RuntimeError(f"{args[0]} exited during startup")
            try:
                with socket.create_connection(("127.0.0.1", port), timeout=1):
                    break
            except ConnectionRefusedError:
                time.sleep(0.05)
        else:
            raise TimeoutError(args[0])
        yield
    finally:
        process.terminate()
        process.wait(timeout=5)


def test(directory, backend):
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        port = sock.getsockname()[1]
    host = f"127.0.0.1:{port}"
    origin = f"https://{host}"
    subprocess.run([
        "openssl", "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "1",
        "-subj", "/CN=localhost", "-addext", "subjectAltName=IP:127.0.0.1",
        "-keyout", "key.pem", "-out", "fullchain.pem",
    ], cwd=directory, check=True, stderr=subprocess.DEVNULL)
    context = ssl.create_default_context(cafile=str(directory / "fullchain.pem"))
    passwords = {name: secrets.token_hex(16) for name in ("owner", "agent")}
    with (directory / "users").open("w") as users:
        for name, password in passwords.items():
            digest = subprocess.check_output(
                ["openssl", "passwd", "-apr1", "-stdin"], input=password, text=True
            )
            users.write(f"{name}:{digest}")

    config = Path(__file__).with_name("site").read_text()
    config = config.replace("192.0.2.10", "127.0.0.1").replace(":7575", f":{port}")
    config = config.replace("192.0.2.0/24", "127.0.0.1/32").replace(":7576", f":{backend}")
    config = config.replace("/etc/nginx/nucleus", str(directory))
    (directory / "nginx.conf").write_text("""
        daemon off;
        pid nginx.pid;
        error_log stderr crit;
        events {}
        http {
            access_log off;
            client_body_temp_path body;
            proxy_temp_path proxy;
            fastcgi_temp_path fastcgi;
            uwsgi_temp_path uwsgi;
            scgi_temp_path scgi;
    """ + config + "}")
    nginx = ["nginx", "-p", str(directory), "-c", "nginx.conf", "-e", "stderr"]
    subprocess.run([*nginx, "-t"], check=True)

    def request(path, status, user=None, body=None, method="GET", source=None, **headers):
        if user:
            token = f"{user}:{passwords[user]}".encode()
            headers["Authorization"] = "Basic " + base64.b64encode(token).decode()
        if body:
            headers["Content-Type"] = "application/x-www-form-urlencoded"
        conn = http.client.HTTPSConnection(host, context=context, timeout=4, source_address=source)
        try:
            conn.request(method, path, body, headers)
            response = conn.getresponse()
            assert response.status == status, (method, path, user, response.status, status)
            return response.headers, response.read().decode()
        finally:
            conn.close()

    helper = directory / "login.py"
    for name in ("login.py", "session.js", "login.html"):
        shutil.copy(Path(__file__).with_name(name), directory)
    helper.write_text(helper.read_text().replace("TTL = 12 * 3600", "TTL = 2"))
    with server(directory, 7578, sys.executable, "-IB", helper), server(directory, port, *nginx):
        owner, agent = passwords
        form = f"username={owner}&password={passwords[owner]}"
        headers, _ = request("/", 302)
        assert headers["Location"].endswith("/login")
        assert "WWW-Authenticate" not in headers
        assert request("/uptime", 302)[0]["Location"].endswith("/login?next=uptime")
        assert 'type="password"' in request("/login", 200)[1]
        request("/live", 401)
        request("/_session", 404)
        request("/healthz", 200)
        request("/login", 403, source=("127.0.0.2", 0))
        request("/board", 403, owner, source=("127.0.0.2", 0))
        request("/status/homelab", 200)
        request("/status/homelab", 403, method="PUT")
        request("/", 403, Host="other.invalid")
        request("/login", 403, method="POST", body=form, Origin="https://other.invalid")
        request("/login", 403, method="POST", body=form)
        request("/login", 401, method="POST", body=form+"bad", Origin=origin)
        request("/login", 403, agent, form, "POST", Origin=origin)
        request("/login", 401, body=f"username={agent}&password={passwords[agent]}",
                method="POST", Origin=origin)
        headers, _ = request("/login?next=uptime", 303, body=form, method="POST", Origin=origin)
        assert headers["Location"].endswith("/uptime")
        raw = headers["Set-Cookie"]
        for flag in ("Secure", "HttpOnly", "SameSite=Strict", "Max-Age=2", "Path=/"):
            assert flag in raw
        cookie = raw.split(";")[0]
        assert "/session.js" in request("/", 200, Cookie=cookie)[1]
        assert "/logout" in request("/session.js", 200)[1]
        request("/live", 200, Cookie=cookie)
        request("/live", 401, Cookie=cookie+"bad")
        request("/board", 403, method="PUT", Cookie=cookie, Origin="null")
        request("/live", 403, agent, Cookie=cookie)
        request("/live", 401, Authorization="Basic " + base64.b64encode(b"owner:wrong").decode(), Cookie=cookie)
        request("/board", 200, owner, method="PUT")
        request("/board", 200, agent)
        request("/board", 403, agent, method="PUT")
        request("/draft", 200, agent, "draft", "POST")
        request("/logout", 403, method="POST", Cookie=cookie, Origin="null")
        headers, _ = request("/logout", 303, method="POST", Cookie=cookie, Origin=origin)
        assert "Max-Age=0" in headers["Set-Cookie"]
        request("/live", 401, Cookie=cookie)
        request("/login", 401, method="POST", body=form+"bad", Origin=origin)
        headers, _ = request("/login", 303, method="POST", body=form, Origin=origin)
        fresh = headers["Set-Cookie"].split(";")[0]
        assert fresh != cookie
        request("/live", 200, Cookie=fresh)
        request("/login", 429, method="POST", body=form, Origin=origin)
        time.sleep(2.1)
        request("/live", 401, Cookie=fresh)


if __name__ == "__main__":
    from http.server import BaseHTTPRequestHandler, HTTPServer
    from threading import Thread

    class Echo(BaseHTTPRequestHandler):
        def do_GET(self):
            assert not any(self.headers.get(k) for k in ("Authorization", "Cookie", "Origin"))
            assert self.headers["Host"] == f"127.0.0.1:{self.server.server_port}"
            if self.path == "/draft":
                assert self.rfile.read(5) == b"draft"
            self.send_response(200)
            self.send_header("Content-Type", "text/html")
            self.end_headers()
            self.wfile.write(b"<title>Nucleus</title>")

        do_POST = do_PUT = do_GET

    if not __debug__:
        sys.exit("Enable assertions")
    with tempfile.TemporaryDirectory() as tmp, HTTPServer(("127.0.0.1", 0), Echo) as echo:
        Thread(target=echo.serve_forever, daemon=True).start()
        test(Path(tmp), echo.server_port)
    print("Login checks passed")
