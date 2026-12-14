"""Vignettes paresseuses, désactivées par défaut.

Génération une par une en arrière-plan via ffmpeg s'il est présent
(sinon rien, sans erreur), petites images, cache disque borné.
Jamais de génération pendant un scan ni en mode modeste.
"""

import hashlib
import shutil
import subprocess
import sys
from pathlib import Path

from PySide6.QtCore import QThread, Signal

MAX_CACHE_FILES = 300
THUMB_WIDTH = 160


def cache_dir(storage_dir) -> Path:
    return Path(storage_dir) / "thumbnails"


def thumbnail_path(storage_dir, video_path) -> Path:
    digest = hashlib.sha1(str(video_path).encode("utf-8")).hexdigest()[:20]
    return cache_dir(storage_dir) / f"{digest}.jpg"


class ThumbnailWorker(QThread):
    """Génère les vignettes manquantes, une à la fois, annulable."""
    ready = Signal(str, str)  # chemin vidéo, chemin vignette

    def __init__(self, storage_dir, video_paths, parent=None):
        super().__init__(parent)
        self._dir = Path(storage_dir)
        self._paths = list(video_paths)

    def run(self):
        ffmpeg = shutil.which("ffmpeg")
        if not ffmpeg:
            return  # pas de ffmpeg : pas de vignettes, le lecteur reste léger
        target_dir = cache_dir(self._dir)
        try:
            target_dir.mkdir(parents=True, exist_ok=True)
            cached = sorted(target_dir.glob("*.jpg"),
                            key=lambda p: p.stat().st_mtime)
            for old in cached[:max(0, len(cached) - MAX_CACHE_FILES)]:
                old.unlink(missing_ok=True)
        except OSError:
            return
        flags = subprocess.CREATE_NO_WINDOW if sys.platform.startswith("win") else 0
        for video in self._paths:
            if self.isInterruptionRequested():
                return
            thumb = thumbnail_path(self._dir, video)
            if thumb.is_file():
                self.ready.emit(str(video), str(thumb))
                continue
            try:
                subprocess.run(
                    [ffmpeg, "-v", "error", "-ss", "30", "-i", str(video),
                     "-frames:v", "1", "-vf", f"scale={THUMB_WIDTH}:-2",
                     "-y", str(thumb)],
                    timeout=15, creationflags=flags,
                    stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            except (OSError, subprocess.TimeoutExpired):
                continue
            if thumb.is_file():
                self.ready.emit(str(video), str(thumb))
