"""Exercise a disposable Nucleus built with --features uptime on 127.0.0.1:7576."""
import json
import subprocess
import sys
import tempfile
import time
from contextlib import contextmanager
from pathlib import Path
from urllib.error import HTTPError
from urllib.request import Request, urlopen


@contextmanager
def instance(directory, enabled):
    env = {"NUCLEUS_UPTIME": "1"} if enabled else {}
    binary = Path(sys.argv[1]).resolve()
    with subprocess.Popen([binary], cwd=directory, env=env, stdout=subprocess.PIPE) as proc:
        try:
            assert proc.stdout.readline().startswith(b"Nucleus at http://127.0.0.1:7576")
            yield
        finally:
            proc.terminate()


def call(path, method="GET", body=None, expected=200):
    payload = json.dumps(body).encode() if body is not None else None
    req = Request("http://127.0.0.1:7576" + path, method=method, data=payload,
                  headers={"Content-Type": "application/json"})
    try:
        response = urlopen(req, timeout=4)
    except HTTPError as exc:
        response = exc
    with response:
        assert response.status == expected, (path, response.status, response.read())
        if expected == 200:
            return json.load(response)


API = "/api/uptime"


def wait_for(state):
    for _ in range(80):
        entry = call(API)["monitors"][0]
        if entry["current"]["status"] == state:
            return entry
        time.sleep(0.05)
    raise AssertionError(state)


def test(directory):
    with instance(directory, False):
        call(API, expected=404)
        assert not list(Path(directory).iterdir())
    with instance(directory, True):
        for path in ("/uptime", API):
            with urlopen("http://127.0.0.1:7576" + path, timeout=4) as response:
                assert response.headers["Cache-Control"] == "no-store"
                if path == "/uptime":
                    page = response.read().decode()
                    assert 'rel="preload" href="/api/uptime/summary" as="fetch"' in page
                    for asset in ("shared.css", "theme.js", "uptime.js", "uptime.css"):
                        assert f'/{asset}?v=' in page
                        with urlopen("http://127.0.0.1:7576/" + asset, timeout=4) as static:
                            assert "private" in static.headers["Cache-Control"]
        root = "http://127.0.0.1:7576"
        with urlopen(root + "/", timeout=4) as response:
            page = response.read().decode()
            assert response.headers["Cache-Control"] == "no-store"
        assert 'href="/board"' in page and 'as="fetch"' in page
        assert "data-live" not in page and "/editor.js" not in page and "/live.js" not in page
        for asset in ("app.js", "style.css"):
            url = "/" + asset + "?v="
            assert url in page
            url += page.split(url, 1)[1].split('"', 1)[0]
            with urlopen(root + url, timeout=4) as response:
                assert "immutable" in response.headers["Cache-Control"]
                if asset == "app.js":
                    module = response.read().decode()
        for asset in ("editor.js", "live.js"):
            prefix = "./" + asset + "?v="
            assert prefix in module
            url = prefix[1:] + module.split(prefix, 1)[1].split('"', 1)[0]
            with urlopen(root + url, timeout=4) as response:
                assert response.headers.get_content_type() == "text/javascript"
                assert "immutable" in response.headers["Cache-Control"]
        with urlopen(root + API, timeout=4) as response:
            tag = response.headers["ETag"]
        conditional = Request(root + API, headers={"If-None-Match": tag})
        try:
            urlopen(conditional, timeout=4)
            raise AssertionError("Unchanged snapshot must return 304")
        except HTTPError as exc:
            assert exc.code == 304 and exc.read() == b""
            assert exc.headers["ETag"] == tag and exc.headers["Cache-Control"] == "no-store"
        config = dict(id="", name="Local", kind="http", interval=60, timeout=5, retries=1,
                      tags=[], paused=False, target="http://127.0.0.1:7576/missing", options={})
        call(API, "POST", dict(config, interval=0), 400)
        config = call(API, "POST", config)
        with urlopen(conditional, timeout=4) as response:
            assert response.headers["ETag"] != tag
            assert json.load(response)["monitors"][0]["monitor"]["id"] == config["id"]
        path = API + "/" + config["id"]
        wait_for("pending")
        call(path + "/check", "POST", expected=204)
        assert wait_for("down")["incidents"][0]["end"] is None
    with instance(directory, True):
        assert wait_for("down")["incidents"]
        config["target"] = "http://127.0.0.1:7576/"
        call(API, "POST", config)
        entry = wait_for("up")
        assert entry["incidents"][0]["end"] and 0 < entry["uptime24"] < 100
        assert call(path) == entry
        summary = call(API + "/summary")["monitors"]
        assert summary == [dict(id=config["id"], name="Local", kind="http",
                                target=config["target"], tags=[], status="up",
                                uptime24=entry["uptime24"],
                                statuses=[s["status"] for s in entry["history"]])]
        call(API, "POST", dict(config, paused=True))
        wait_for("paused")
        call(path + "/check", "POST", expected=400)
        call(path, "DELETE", expected=204)
        call(path, expected=404)
        assert not call(API + "/summary")["monitors"]
        assert not call(API)["monitors"]
        push = call(API, "POST", dict(config, id="", kind="push", target=""))
        url = "/push/" + push["options"]["token"]
        call(url, "POST", expected=204)
        wait_for("up")
        assert push["options"]["token"] not in json.dumps(call(API + "/summary"))
        call(API + "/" + push["id"], "DELETE", expected=204)
        call(url, expected=404)


if __name__ == "__main__":
    if not __debug__:
        sys.exit("Run without optimization to enable assertions")
    with tempfile.TemporaryDirectory() as root:
        test(root)
    print("Uptime lifecycle passed")
