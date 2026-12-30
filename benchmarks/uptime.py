"""Linux RSS smoke test for an uptime-capable release binary on a free port 7576."""

import json
import statistics
import subprocess
import tempfile
import threading
import time
from http.client import HTTPConnection
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

BINARY = Path(__file__).resolve().parents[1] / "target/release/nucleus"


class Probe(BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(204)
        self.end_headers()

    def log_message(self, *args):
        pass


def trial(port, enabled):
    with tempfile.TemporaryDirectory() as work:
        if enabled:
            monitors = [
                dict(id=f"{n:x}", name=f"HTTP {n}", kind="http",
                     target=f"http://127.0.0.1:{port}/{n}", interval=60,
                     timeout=5, retries=0, tags=[], options={}, paused=False)
                for n in range(16)
            ]
            (Path(work) / "monitors.json").write_text(json.dumps(monitors))
        with subprocess.Popen(
            [BINARY], env={"NUCLEUS_UPTIME": str(int(enabled))},
            cwd=work, stdout=subprocess.PIPE
        ) as child:
            try:
                if not child.stdout.readline().startswith(b"Nucleus at http://127.0.0.1:7576"):
                    raise RuntimeError("Nucleus failed to bind")
                time.sleep(2.5)
                connection = HTTPConnection("127.0.0.1", 7576, timeout=5)
                connection.request("GET", "/api/uptime")
                response = connection.getresponse()
                if enabled:
                    rows = json.load(response)["monitors"]
                    if len(rows) != 16 or any(m["current"]["status"] != "up" for m in rows):
                        raise RuntimeError("Checks did not complete")
                elif response.status != 404:
                    raise RuntimeError("Monitoring is still enabled")
                connection.close()
                time.sleep(0.25)
                memory = Path(f"/proc/{child.pid}/smaps_rollup").read_text()
                return int(memory.split("Rss:")[1].split()[0]) / 1024
            finally:
                child.terminate()


if __name__ == "__main__":
    with ThreadingHTTPServer(("127.0.0.1", 0), Probe) as server:
        threading.Thread(target=server.serve_forever, daemon=True).start()
        rows = [{"on" if flag else "off": trial(server.server_port, flag)
                 for flag in (False, True)} for _ in range(3)]
        server.shutdown()
    print(json.dumps({"rss_mib": rows, "median_mib": {
        key: statistics.median(row[key] for row in rows) for key in ("on", "off")
    }}, indent=2))
