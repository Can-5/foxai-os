#!/usr/bin/env python3
"""Serves a folder to the test machine the way GitHub does: the first address
only leads to another one, and a download can go on in the middle.

    serve.py PORT FOLDER
"""
import http.server
import os
import shutil
import sys

PORT, FOLDER = int(sys.argv[1]), sys.argv[2]


class Server(http.server.BaseHTTPRequestHandler):
    def do_HEAD(self):
        self.answer(False)

    def do_GET(self):
        self.answer(True)

    def answer(self, body):
        name = os.path.basename(self.path)
        if not self.path.startswith("/real/"):
            self.send_response(302)
            self.send_header("Location", "/real/" + name)
            self.send_header("Content-Length", "0")
            return self.end_headers()
        try:
            file = open(os.path.join(FOLDER, name), "rb")
        except OSError:
            return self.send_error(404)
        with file:
            size = os.fstat(file.fileno()).st_size
            start = int(self.headers.get("Range", "bytes=0-").removeprefix("bytes=").split("-")[0])
            self.send_response(206 if "Range" in self.headers else 200)
            self.send_header("Content-Length", str(size - start))
            self.end_headers()
            if body:
                file.seek(start)
                shutil.copyfileobj(file, self.wfile, 1024 * 1024)


http.server.ThreadingHTTPServer(("127.0.0.1", PORT), Server).serve_forever()
