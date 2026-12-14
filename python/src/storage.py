"""Stockage local : réglages, bibliothèque, historique, reprise.

Un seul fichier JSON dans %APPDATA%\\LecteurMkvPro (Windows) ou
~/.local/share/LecteurMkvPro (repli, utile pour les tests).
Aucun envoi sur Internet, écriture atomique et peu fréquente.
"""

import json
import os
import shutil
import sys
import time
from pathlib import Path

VIDEO_EXTENSIONS = {".mkv", ".mp4", ".avi", ".mov", ".webm", ".m4v",
                    ".ts", ".wmv", ".flv", ".mpg", ".mpeg", ".3gp"}
SUBTITLE_EXTENSIONS = {".srt", ".ass", ".vtt", ".ssa"}
MAX_HISTORY = 50
MAX_LIBRARY = 20000  # borne mémoire de l'index bibliothèque

DEFAULT_SETTINGS = {
    "theme": "dark",            # dark | light | auto
    "close_behavior": "quit",   # quit | tray
    "modest_mode": "auto",      # auto | on | off
    "animations": True,
    "thumbnails": False,        # désactivées par défaut (légèreté)
    "volume": 100,
    "library_folders": [],
}


def _base_dir() -> Path:
    if sys.platform.startswith("win"):
        return Path(os.environ.get("APPDATA")
                    or Path.home() / "AppData" / "Roaming")
    return Path.home() / ".local" / "share"


def app_data_dir() -> Path:
    return _base_dir() / "Pandia"


def migrate_legacy_data() -> None:
    """Copie LecteurMkvPro -> Pandia une seule fois, sans rien effacer."""
    new_dir, legacy_dir = app_data_dir(), _base_dir() / "LecteurMkvPro"
    if (new_dir / "data.json").is_file() or not legacy_dir.is_dir():
        return
    try:
        shutil.copytree(legacy_dir, new_dir, dirs_exist_ok=True)
    except OSError:
        pass  # en cas d'échec, Pandia repart proprement, l'ancien reste intact


def total_ram_gb() -> float | None:
    """RAM totale en Go, ou None si inconnue (repli propre hors Windows)."""
    if sys.platform.startswith("win"):
        try:
            import ctypes

            class MemoryStatus(ctypes.Structure):
                _fields_ = [("dwLength", ctypes.c_ulong),
                            ("dwMemoryLoad", ctypes.c_ulong),
                            ("ullTotalPhys", ctypes.c_ulonglong),
                            ("ullAvailPhys", ctypes.c_ulonglong),
                            ("ullTotalPageFile", ctypes.c_ulonglong),
                            ("ullAvailPageFile", ctypes.c_ulonglong),
                            ("ullTotalVirtual", ctypes.c_ulonglong),
                            ("ullAvailVirtual", ctypes.c_ulonglong),
                            ("ullAvailExtendedVirtual", ctypes.c_ulonglong)]

            status = MemoryStatus()
            status.dwLength = ctypes.sizeof(MemoryStatus)
            if ctypes.windll.kernel32.GlobalMemoryStatusEx(ctypes.byref(status)):
                return status.ullTotalPhys / (1024 ** 3)
        except Exception:
            return None
        return None
    try:
        return os.sysconf("SC_PAGE_SIZE") * os.sysconf("SC_PHYS_PAGES") / (1024 ** 3)
    except (ValueError, OSError, AttributeError):
        return None


def system_prefers_dark() -> bool:
    """Thème Windows (AppsUseLightTheme), repli sombre hors Windows."""
    if sys.platform.startswith("win"):
        try:
            import winreg
            key = winreg.OpenKey(
                winreg.HKEY_CURRENT_USER,
                r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
            value, _ = winreg.QueryValueEx(key, "AppsUseLightTheme")
            return value == 0
        except Exception:
            return True
    return True


def is_modest_machine() -> bool:
    ram = total_ram_gb()
    if ram is not None and ram <= 4.5:
        return True
    return (os.cpu_count() or 4) <= 2


def path_key(path) -> str:
    return os.path.normcase(os.path.abspath(str(path)))


class Storage:
    """Réglages + bibliothèque + historique, sauvegardés en JSON local."""

    def __init__(self, directory=None):
        if directory is None:
            migrate_legacy_data()
        self.dir = Path(directory) if directory else app_data_dir()
        self.file = self.dir / "data.json"
        self.settings = dict(DEFAULT_SETTINGS)
        self.library = {}   # clé chemin normalisé -> {path, name, size, mtime}
        self.history = []   # [{path, position, duration, last_played}], récent d'abord
        self._load()

    # --- persistance ---------------------------------------------------
    def _load(self):
        try:
            data = json.loads(self.file.read_text(encoding="utf-8"))
        except (OSError, ValueError):
            return
        if isinstance(data.get("settings"), dict):
            self.settings.update({k: v for k, v in data["settings"].items()
                                  if k in DEFAULT_SETTINGS})
        if isinstance(data.get("library"), dict):
            self.library = data["library"]
        if isinstance(data.get("history"), list):
            self.history = data["history"][:MAX_HISTORY]

    def save(self):
        try:
            self.dir.mkdir(parents=True, exist_ok=True)
            tmp = self.file.with_suffix(".tmp")
            tmp.write_text(json.dumps(
                {"settings": self.settings, "library": self.library,
                 "history": self.history}, ensure_ascii=False),
                encoding="utf-8")
            tmp.replace(self.file)  # atomique : jamais de JSON à moitié écrit
        except OSError:
            pass  # un échec de sauvegarde ne doit jamais planter le lecteur

    # --- réglages ------------------------------------------------------
    def get(self, name):
        return self.settings.get(name, DEFAULT_SETTINGS.get(name))

    def set(self, name, value, save=True):
        self.settings[name] = value
        if save:
            self.save()

    def modest_active(self) -> bool:
        mode = self.get("modest_mode")
        if mode == "on":
            return True
        if mode == "off":
            return False
        return is_modest_machine()

    def effective_theme(self) -> str:
        theme = self.get("theme")
        if theme == "auto":
            return "dark" if system_prefers_dark() else "light"
        return theme if theme in ("dark", "light") else "dark"

    # --- bibliothèque --------------------------------------------------
    def upsert_library_batch(self, entries) -> int:
        """Ajoute/maj un lot d'entrées en O(lot). Retourne le nb de nouveautés."""
        added = 0
        for entry in entries:
            key = path_key(entry["path"])
            if key not in self.library:
                if len(self.library) >= MAX_LIBRARY:
                    break
                added += 1
            self.library[key] = entry
        return added

    def library_items(self, query=""):
        items = sorted(self.library.values(), key=lambda e: e["name"].lower())
        if query:
            q = query.lower()
            items = [e for e in items if q in e["name"].lower()]
        return items

    # --- historique / reprise ------------------------------------------
    def record_playback(self, path, position, duration):
        key = path_key(path)
        self.history = [h for h in self.history if path_key(h["path"]) != key]
        self.history.insert(0, {"path": str(path), "position": float(position or 0),
                                "duration": float(duration or 0),
                                "last_played": time.time()})
        del self.history[MAX_HISTORY:]

    def resume_position(self, path) -> float:
        """Position de reprise, 0 si début/fin de vidéo ou inconnu."""
        key = path_key(path)
        for entry in self.history:
            if path_key(entry["path"]) == key:
                pos, dur = entry.get("position", 0), entry.get("duration", 0)
                if pos > 10 and (dur <= 0 or pos < dur - 10):
                    return float(pos)
                return 0.0
        return 0.0

    def recents(self):
        return [h for h in self.history if Path(h["path"]).is_file()]

    def clear_history(self):
        self.history = []
        self.save()
