"""Serves this folder on 127.0.0.1, to nobody but this machine.

python3 serve.py                 until Ctrl+C, at http://127.0.0.1:8123/shop.html
python3 serve.py <command...>    while the command runs; its last argument is the address, on a port that is free
"""

import http.server
import subprocess
import sys
import threading
from pathlib import Path


class Files(http.server.SimpleHTTPRequestHandler):
    def __init__(self, *given, **named):
        super().__init__(*given, directory=str(Path(__file__).resolve().parent), **named)

    def log_message(self, *said):
        pass


def main() -> int:
    command = sys.argv[1:]
    with http.server.ThreadingHTTPServer(("127.0.0.1", 0 if command else 8123), Files) as server:
        address = f"http://127.0.0.1:{server.server_port}/shop.html"
        print(f"The shop is at {address}", flush=True)
        try:
            if not command:
                server.serve_forever()
            threading.Thread(target=server.serve_forever, daemon=True).start()
            return subprocess.call([*command, address])
        except KeyboardInterrupt:
            return 130


if __name__ == "__main__":
    sys.exit(main())
