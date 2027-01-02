#!/usr/bin/env python3
"""The installer's download against a server that behaves badly."""
import hashlib
import http.server
import os
import sys
import tempfile
import threading
import unittest

import requests

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "../../iso/installer-code"))
import foxai_image  # noqa: E402

DATA = os.urandom(7 * 1024 * 1024 + 123)
HALF = len(DATA) // 2
FILES = {"/real/a.img.part1of2": DATA[:HALF], "/real/a.img.part2of2": DATA[HALF:], "/real/one.img": DATA}


class Server(http.server.BaseHTTPRequestHandler):
    breaks = 0       # answers that end early
    ranges = True
    dead = False     # no data at all after the size
    asked = []

    def log_message(self, *_):
        pass

    def do_HEAD(self):
        self.answer(False)

    def do_GET(self):
        self.answer(True)

    def answer(self, body):
        if not self.path.startswith("/real/"):
            self.send_response(302)
            self.send_header("Location", "/real" + self.path)
            self.send_header("Content-Length", "0")
            return self.end_headers()
        data = FILES.get(self.path)
        if data is None:
            return self.send_error(404)
        start = 0
        if body and Server.ranges and self.headers.get("Range"):
            start = int(self.headers["Range"].removeprefix("bytes=").rstrip("-"))
            Server.asked.append(start)
            self.send_response(206)
        else:
            self.send_response(200)
        self.send_header("Content-Length", str(len(data) - start))
        self.end_headers()
        if not body:
            return
        piece = data[start:]
        if Server.dead:
            piece = b""
        elif Server.breaks > 0:
            Server.breaks -= 1
            piece = piece[:1024 * 1024 + 17]
        self.wfile.write(piece)
        self.close_connection = True


class Image(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Server)
        threading.Thread(target=cls.server.serve_forever, daemon=True).start()
        cls.base = "http://127.0.0.1:{}".format(cls.server.server_port)

    def setUp(self):
        Server.breaks, Server.ranges, Server.dead, Server.asked = 0, True, False, []
        self.file = tempfile.NamedTemporaryFile()
        self.addCleanup(self.file.close)
        self.said = []

    def fetch(self, name):
        foxai_image.Fetch(requests.Session, self.base + name, self.file.name,
                          lambda *a: self.said.append(a), wait=lambda _: None).run()
        with open(self.file.name, "rb") as f:
            return hashlib.sha256(f.read()).hexdigest()

    def test_names(self):
        self.assertEqual(foxai_image.parts("http://x/a.img"), ["http://x/a.img"])
        self.assertEqual(foxai_image.parts("http://x/a.part1of3"), ["http://x/a.part{}of3".format(n) for n in (1, 2, 3)])
        self.assertEqual(foxai_image.parts("http://x/a.part2of3"), ["http://x/a.part2of3"])

    def test_two_parts_behind_a_redirection(self):
        self.assertEqual(self.fetch("/a.img.part1of2"), hashlib.sha256(DATA).hexdigest())
        self.assertEqual(self.said[-1][:2], (len(DATA), len(DATA)))

    def test_one_file(self):
        self.assertEqual(self.fetch("/one.img"), hashlib.sha256(DATA).hexdigest())

    def test_goes_on_where_the_line_broke(self):
        Server.breaks = 5
        self.assertEqual(self.fetch("/a.img.part1of2"), hashlib.sha256(DATA).hexdigest())
        self.assertGreater(max(Server.asked), 1024 * 1024)
        self.assertEqual(self.said[-1][0], len(DATA))

    def test_gives_up_when_nothing_comes(self):
        Server.dead = True
        with self.assertRaises(requests.exceptions.RequestException):
            self.fetch("/one.img")

    def test_a_server_that_cannot_go_on_is_an_error(self):
        Server.breaks, Server.ranges = 1, False
        with self.assertRaises(requests.exceptions.RequestException):
            self.fetch("/one.img")

    def test_missing_part(self):
        with self.assertRaises(requests.exceptions.RequestException):
            self.fetch("/b.img.part1of2")

    def test_sizes(self):
        with requests.Session() as s:
            self.assertEqual(sum(foxai_image.sizes(s, self.base + "/a.img.part1of2")), len(DATA))

    def test_size_without_a_network(self):
        # Nobody listens there, as on a computer before its Wi-Fi is set up.
        nowhere = "http://127.0.0.1:1/a.img.part1of2"
        self.addCleanup(setattr, foxai_image, "SIZE", foxai_image.SIZE)
        with requests.Session() as s:
            foxai_image.SIZE = 0
            with self.assertRaises(requests.exceptions.ConnectionError):
                foxai_image.expected(s, nowhere)
            foxai_image.SIZE = 42
            self.assertEqual(foxai_image.expected(s, nowhere), 42)
            self.assertEqual(foxai_image.expected(s, self.base + "/a.img.part1of2"), len(DATA))
            # A release that is not there is an error at once.
            with self.assertRaises(requests.exceptions.HTTPError):
                foxai_image.expected(s, self.base + "/b.img.part1of2")

    def test_waits_for_a_network_that_comes_back(self):
        waits, real = [], foxai_image.sizes
        self.addCleanup(setattr, foxai_image, "sizes", real)

        def once_broken(*a, **k):
            if not waits:
                raise requests.exceptions.ConnectionError("away")
            return real(*a, **k)
        foxai_image.sizes = once_broken
        foxai_image.Fetch(requests.Session, self.base + "/one.img", self.file.name,
                          lambda *a: None, wait=waits.append).run()
        self.assertEqual(waits, [2])


if __name__ == "__main__":
    unittest.main()
