"""Fetches the system image for Anaconda, the installer.

Anaconda's own download asks one address, follows no redirection when it asks
for the size, and begins again from nothing when the line breaks. This one
follows redirections, takes an image that lies there in parts, fetches the parts
at the same time and goes on where it stopped.

The checksum of the whole image is checked by Anaconda afterwards.
"""
import os
import re
import threading
import time

import requests

CHUNK = 1024 * 1024
TIMEOUT = (20, 60)
# Tries in a row that bring nothing at all before it gives up.
TRIES = 12
# Size of the image in bytes. build.sh fills it in.
SIZE = 0


def parts(url):
    """x.img.part1of3 stands for three files, any other address for itself."""
    match = re.fullmatch(r"(.*\.part)1of([1-9])", url)
    if not match:
        return [url]
    return ["{}{}of{}".format(match[1], n, match[2]) for n in range(1, int(match[2]) + 1)]


def sizes(session, url, **options):
    """The size of each part in bytes. Raises RequestException."""
    found = []
    for part in parts(url):
        response = session.head(part, allow_redirects=True, timeout=TIMEOUT, **options)
        response.raise_for_status()
        size = int(response.headers.get("content-length") or 0)
        if size <= 0:
            raise requests.exceptions.RequestException("{}: no size".format(part))
        found.append(size)
    return found


def expected(session, url, **options):
    """Bytes of the whole image, also while there is no network yet.

    Anaconda asks this before the user has seen a page, and ends itself when it
    gets an error. A computer with Wi-Fi only would never come to its settings.
    """
    try:
        return sum(sizes(session, url, **options))
    except (requests.exceptions.ConnectionError, requests.exceptions.Timeout):
        if not SIZE:
            raise
        return SIZE


class Fetch:
    """One download. `new_session` is called once for each part."""

    def __init__(self, new_session, url, path, report, wait=time.sleep, **options):
        self._new_session = new_session
        self._url = url
        self._path = path
        self._report = report
        self._wait = wait
        self._options = options
        self._lock = threading.Lock()
        self._done = 0
        self._error = None

    def run(self):
        """Raises RequestException or OSError when it cannot be finished."""
        all_sizes = self._sizes()
        total = sum(all_sizes)
        # A full disk shows now and not after an hour.
        with open(self._path, "wb") as image:
            os.posix_fallocate(image.fileno(), 0, total)

        threads = []
        start = 0
        for part, size in zip(parts(self._url), all_sizes):
            thread = threading.Thread(target=self._guarded, args=(part, start, size), daemon=True)
            thread.start()
            threads.append(thread)
            start += size

        before, since = 0, time.monotonic()
        speed = 0.0
        while any(t.is_alive() for t in threads):
            threads[0].join(1) if threads[0].is_alive() else time.sleep(1)
            now, done = time.monotonic(), self._done
            speed = 0.8 * speed + 0.2 * (done - before) / max(now - since, 0.001) if before else done / max(now - since, 0.001)
            before, since = done, now
            self._report(done, total, speed)
        if self._error:
            raise self._error
        self._report(total, total, speed)

    def _sizes(self):
        """The disk is ready by now: a short break must not end it all."""
        failed = 0
        while True:
            try:
                with self._new_session() as session:
                    return sizes(session, self._url, **self._options)
            except (requests.exceptions.ConnectionError, requests.exceptions.Timeout):
                failed += 1
                if failed >= TRIES:
                    raise
                self._wait(min(2 ** failed, 30))

    def _guarded(self, url, start, size):
        try:
            self._part(url, start, size)
        except Exception as e:  # pylint: disable=broad-except
            self._error = self._error or e

    def _part(self, url, start, size):
        have, failed = 0, 0
        with self._new_session() as session, open(self._path, "r+b") as image:
            while have < size:
                if self._error:
                    return
                before = have
                try:
                    have = self._piece(session, url, image, start, have, size)
                except requests.exceptions.RequestException as e:
                    have = image.tell() - start
                    failed = 0 if have > before else failed + 1
                    if failed >= TRIES:
                        raise
                    print("{}: {} of {}, again: {}".format(url, have, size, e))
                    self._wait(min(2 ** failed, 30))

    def _piece(self, session, url, image, start, have, size):
        """Reads on from `have` until the end or until the line breaks."""
        image.seek(start + have)
        # Each time from the first address: where it leads to is valid for a
        # short time only.
        with session.get(
            url, headers={"Range": "bytes={}-".format(have), "Accept-Encoding": "identity"},
            stream=True, timeout=TIMEOUT, **self._options
        ) as response:
            response.raise_for_status()
            if response.status_code != 206 and have:
                raise requests.exceptions.RequestException("the server cannot go on in the middle")
            for data in response.iter_content(CHUNK):
                # More than was announced must not reach the next part.
                data = data[:size - have]
                image.write(data)
                have += len(data)
                with self._lock:
                    self._done += len(data)
        if have < size:
            raise requests.exceptions.ConnectionError("the line broke")
        return have


def words(done, total, speed):
    """1.2 / 2.3 GB, 21 MB/s"""
    return "{:.1f} / {:.1f} GB, {:.0f} MB/s".format(done / 1e9, total / 1e9, speed / 1e6)
