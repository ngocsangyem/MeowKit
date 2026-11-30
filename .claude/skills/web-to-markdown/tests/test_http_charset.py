"""Exercise charset detection on a real streamed HTTP response."""
import importlib.util
import sys
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path


def test_streamed_html_uses_installed_charset_detector():
    scripts = Path(__file__).resolve().parents[1] / "scripts"
    sys.path.insert(0, str(scripts))
    try:
        spec = importlib.util.spec_from_file_location("web_http_fetch", scripts / "http_fetch.py")
        http_fetch = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(http_fetch)
    finally:
        sys.path.pop(0)

    class Handler(BaseHTTPRequestHandler):
        def do_GET(self):
            self.send_response(200)
            self.send_header("Content-Type", "text/html")
            self.end_headers()
            self.wfile.write("<p>Tiếng Việt rõ ràng</p>".encode("utf-8"))

        def log_message(self, *_args):
            pass

    server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    thread = threading.Thread(target=server.serve_forever, daemon=True)
    thread.start()
    try:
        text, status, _ = http_fetch.static_fetch(f"http://127.0.0.1:{server.server_port}/")
        assert status == 200
        assert "Tiếng Việt rõ ràng" in text
    finally:
        server.shutdown()
        server.server_close()
        thread.join()
