"""Cover art for the shelf: Steam capsules with an on-disk cache.

Opening a shelf of 100 games should not fire 100 synchronous requests. Covers
are fetched in the background with Qt's network stack, written to
``covers/<hash>.jpg`` and reused offline. A local file chosen by the user wins.
"""

from __future__ import annotations

import hashlib
from pathlib import Path

from PyQt6.QtCore import QObject, QRect, QSize, Qt, QUrl, pyqtSignal
from PyQt6.QtGui import QColor, QFont, QImage, QPainter, QPainterPath, QPixmap
from PyQt6.QtNetwork import QNetworkAccessManager, QNetworkReply, QNetworkRequest
from PyQt6.QtWidgets import QApplication

PLACEHOLDER_COLORS = [
    "#6d4aff", "#0f766e", "#b45309", "#9d174d", "#1d4ed8",
    "#7c3aed", "#047857", "#b91c1c", "#0369a1", "#a16207",
]


def _initials(name: str) -> str:
    words = [word for word in str(name).strip().split() if word]
    if not words:
        return "?"
    if len(words) == 1:
        return words[0][:2].upper()
    return (words[0][0] + words[1][0]).upper()


def placeholder(name: str, size: QSize = QSize(128, 170)) -> QPixmap:
    colour = PLACEHOLDER_COLORS[sum(ord(char) for char in name) % len(PLACEHOLDER_COLORS)]
    pixmap = QPixmap(size)
    pixmap.fill(Qt.GlobalColor.transparent)
    painter = QPainter(pixmap)
    painter.setRenderHint(QPainter.RenderHint.Antialiasing)
    painter.setPen(Qt.PenStyle.NoPen)
    painter.setBrush(QColor(colour))
    painter.drawRoundedRect(0, 0, size.width(), size.height(), 16, 16)
    # a soft diagonal highlight so the tile is not flat
    highlight = QColor(255, 255, 255, 26)
    painter.setBrush(highlight)
    painter.drawPolygon(
        [
            pixmap.rect().topLeft(),
            pixmap.rect().topRight(),
            pixmap.rect().bottomRight(),
        ]
    )
    painter.setPen(QColor("#ffffff"))
    painter.setFont(QFont("Segoe UI", max(16, size.width() // 4), QFont.Weight.Bold))
    painter.drawText(QRect(0, 0, size.width(), size.height()), Qt.AlignmentFlag.AlignCenter, _initials(name))
    painter.end()
    return pixmap


def rounded(pixmap: QPixmap, size: QSize = QSize(128, 170), radius: int = 16) -> QPixmap:
    if pixmap.isNull():
        return pixmap
    scaled = pixmap.scaled(
        size,
        Qt.AspectRatioMode.KeepAspectRatioByExpanding,
        Qt.TransformationMode.SmoothTransformation,
    )
    x = max(0, (scaled.width() - size.width()) // 2)
    y = max(0, (scaled.height() - size.height()) // 2)
    cropped = scaled.copy(x, y, size.width(), size.height())
    output = QPixmap(size)
    output.fill(Qt.GlobalColor.transparent)
    painter = QPainter(output)
    painter.setRenderHint(QPainter.RenderHint.Antialiasing)
    path = QPainterPath()
    path.addRoundedRect(0, 0, size.width(), size.height(), radius, radius)
    painter.setClipPath(path)
    painter.drawPixmap(0, 0, cropped)
    painter.end()
    return output


class CoverCache(QObject):
    loaded = pyqtSignal(str)

    def __init__(self, cache_dir: Path, parent=None) -> None:
        super().__init__(parent)
        self.cache_dir = cache_dir
        self._cache: dict[str, QPixmap] = {}
        self._failed: set[str] = set()
        self._pending: set[str] = set()
        self._replies: dict[QNetworkReply, str] = {}
        self._network = QNetworkAccessManager(self)
        self._network.finished.connect(self._on_finished)

    # ------------------------------------------------------------------ public
    def pixmap(self, url: str, name: str = "", size: QSize = QSize(128, 170)) -> QPixmap:
        """Cached cover, or a generated placeholder while the real one arrives."""
        url = str(url or "").strip()
        if not url:
            return placeholder(name or "?", size)
        if url in self._cache:
            return self._cache[url]
        if url.startswith("http://") or url.startswith("https://"):
            cached = self._cache_file(url)
            if cached.exists():
                pixmap = QPixmap(str(cached))
                if not pixmap.isNull():
                    pixmap = rounded(pixmap, size)
                    self._cache[url] = pixmap
                    return pixmap
            if url not in self._failed:
                self._request(url)
            return placeholder(name or "?", size)
        path = Path(url).expanduser()
        if path.exists():
            pixmap = QPixmap(str(path))
            if not pixmap.isNull():
                pixmap = rounded(pixmap, size)
                self._cache[url] = pixmap
                return pixmap
        return placeholder(name or "?", size)

    def _cache_file(self, url: str) -> Path:
        return self.cache_dir / (hashlib.sha1(url.encode("utf-8")).hexdigest() + ".img")

    def _request(self, url: str) -> None:
        if url in self._pending or QApplication.instance() is None:
            return
        self._pending.add(url)
        request = QNetworkRequest(QUrl(url))
        request.setAttribute(
            QNetworkRequest.Attribute.CacheLoadControlAttribute,
            QNetworkRequest.CacheLoadControl.PreferCache,
        )
        request.setHeader(QNetworkRequest.KnownHeaders.UserAgentHeader, "GameHours/1.0")
        reply = self._network.get(request)
        self._replies[reply] = url

    def _on_finished(self, reply: QNetworkReply) -> None:
        url = self._replies.pop(reply, "")
        self._pending.discard(url)
        try:
            if reply.error() != QNetworkReply.NetworkError.NoError:
                if url:
                    self._failed.add(url)
                return
            data = bytes(reply.readAll())
            image = QImage.fromData(data)
            if image.isNull():
                if url:
                    self._failed.add(url)
                return
            pixmap = QPixmap.fromImage(image)
            try:
                self.cache_dir.mkdir(parents=True, exist_ok=True)
                pixmap.save(str(self._cache_file(url)), "PNG")
            except OSError:
                pass
            self._cache[url] = rounded(pixmap)
            if url:
                self.loaded.emit(url)
        finally:
            reply.deleteLater()

    def clear_memory(self) -> None:
        self._cache.clear()
