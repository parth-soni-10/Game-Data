"""Rotating log file, next to config.json, for debugging missed detections."""

from __future__ import annotations

import logging
import sys
from logging.handlers import RotatingFileHandler

from .config import AppPaths


def setup_logging(paths: AppPaths, level: int = logging.INFO) -> logging.Logger:
    paths.log_dir.mkdir(parents=True, exist_ok=True)
    logger = logging.getLogger("gamehours")
    logger.setLevel(logging.DEBUG)
    logger.propagate = False
    if logger.handlers:  # already configured (e.g. a second call in tests)
        return logger

    formatter = logging.Formatter(
        "%(asctime)s %(levelname)-7s [%(threadName)s] %(name)s: %(message)s"
    )
    file_handler = RotatingFileHandler(
        paths.log_file, maxBytes=1_000_000, backupCount=3, encoding="utf-8"
    )
    file_handler.setLevel(logging.DEBUG)  # polls are logged at DEBUG
    file_handler.setFormatter(formatter)
    logger.addHandler(file_handler)

    if not getattr(sys, "frozen", False):
        console = logging.StreamHandler()
        console.setLevel(level)
        console.setFormatter(formatter)
        logger.addHandler(console)

    return logger
