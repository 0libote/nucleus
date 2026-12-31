"""Run a disposable Nucleus and nginx on loopback. Requires a free port 7576."""
import base64
import http.client
import json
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


def test(directory, binary):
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

    config = Path(__file__).with_name("nucleus.conf").read_text()
    config = config.replace("192.0.2.10", "127.0.0.1").replace(":7575", f":{port}")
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

    def request(path, status, user=None, method="GET", body=None, **headers):
        if user:
            token = f"{user}:{passwords[user]}".encode()
            headers["Authorization"] = "Basic " + base64.b64encode(token).decode()
        if body:
            headers["Content-Type"] = "application/json"
        conn = http.client.HTTPSConnection(host, context=context, timeout=5)
        try:
            conn.request(method, path, body, headers)
            response = conn.getresponse()
            assert response.status == status, (method, path, user, response.status, status)
            if status == 401:
                assert response.getheader("WWW-Authenticate").startswith("Basic ")
            if path != "/live":
                return response.read().decode()
        finally:
            conn.close()

    with server(directory, 7576, binary), server(directory, port, *nginx):
        listeners = subprocess.check_output(["ss", "-Hlnt", "sport = :7576"], text=True)
        assert [line.split()[3] for line in listeners.splitlines()] == ["127.0.0.1:7576"]
        plain = http.client.HTTPConnection(host, timeout=5)
        plain.request("GET", "/board?test=1")
        redirect = plain.getresponse()
        assert redirect.status == 308
        assert redirect.getheader("Location") == origin + "/board?test=1"
        plain.close()

        for path in ("/", "/app.js", "/editor.js", "/agent.md", "/board", "/draft", "/live", "/validate"):
            request(path, 401)
        request("/board", 401, method="PUT")
        request("/draft", 401, method="POST")
        request("/", 401, Authorization="Basic " + base64.b64encode(b"owner:wrong").decode())
        request("/", 403, "owner", Host="other.invalid")
        request("/", 200, "owner")
        assert origin + "/agent.md" in request("/editor.js", 200, "owner")
        request("/agent.md", 200, "agent")
        assert json.loads(request("/board", 200, "agent")) is None
        board = json.loads(request("/example.json", 200, "agent"))
        change = json.dumps({"base": None, "draft": board})
        for bad in ("null", origin + ".invalid", "https://other.invalid"):
            request("/board", 403, "owner", "PUT", change, Origin=bad)
        request("/live", 403, "owner", Origin="https://other.invalid")
        request("/live", 403, "agent")
        for path in ("/uptime", "/api/uptime", "/uptime.js"):
            request(path, 401)
            request(path, 403, "agent")
        request("/api/uptime", 403, "agent", "POST", "{}")
        backend = http.client.HTTPConnection("127.0.0.1", 7576, timeout=5)
        backend.request("GET", "/live")
        live = backend.getresponse()
        # The proxy can also be installed on releases predating /live.
        assert live.status in (200, 404)
        request("/live", live.status, "owner", Origin=origin)
        live.close()
        backend.close()
        request("/validate", 403, "agent", "POST", json.dumps(board))
        request("/board", 403, "agent", "PUT", change)
        assert request("/draft", 200, "agent", "POST", change) == origin + "/#review"
        assert json.loads(request("/draft", 200, "agent"))["draft"] == board
        request("/board", 204, "owner", "PUT", change, Origin=origin)
        assert json.loads(request("/board", 200, "owner")) == board


if __name__ == "__main__":
    if not __debug__:
        sys.exit("Run without Python optimization so assertions are enabled")
    if subprocess.check_output(["ss", "-Hlnt", "sport = :7576"]):
        sys.exit("Port 7576 is occupied. Use an isolated test host.")
    with tempfile.TemporaryDirectory() as tmp:
        test(Path(tmp), Path(sys.argv[1]).resolve())
    print("Nucleus LAN proxy checks passed")
