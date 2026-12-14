"""Moteur de lecture vidéo basé sur libmpv."""

import os
import sys
from pathlib import Path


def _assets_dir() -> Path:
    if getattr(sys, "frozen", False):
        return Path(sys._MEIPASS) / "assets"
    return Path(__file__).resolve().parent.parent / "assets"


def _load_mpv():
    """Charge libmpv depuis le dossier assets, avec une erreur claire."""
    assets = _assets_dir()
    dll = assets / "libmpv-2.dll"
    if sys.platform.startswith("win") and not dll.is_file():
        raise RuntimeError(
            "libmpv-2.dll est introuvable.\n\n"
            f"Place le fichier dans :\n{dll}\n\n"
            "Voir les instructions dans README.md."
        )
    if hasattr(os, "add_dll_directory") and assets.is_dir():
        os.add_dll_directory(str(assets))
    os.environ["PATH"] = str(assets) + os.pathsep + os.environ.get("PATH", "")
    try:
        import mpv
    except OSError as exc:
        raise RuntimeError(
            "Impossible de charger libmpv-2.dll. Vérifie qu'il s'agit bien "
            "d'une build Windows 64 bits et que Python est aussi en 64 bits.\n\n"
            f"Détail : {exc}"
        ) from exc
    return mpv


class VideoEngine:
    """Enveloppe autour de libmpv, rendue dans une fenêtre native Qt."""

    def __init__(self, wid, on_time=None, on_duration=None, on_pause=None,
                 on_end=None, on_file_loaded=None, modest=False):
        mpv = _load_mpv()
        # Caches bornés : le lecteur ne doit jamais gonfler en RAM.
        # Décodage matériel si dispo, repli logiciel propre (auto-safe).
        self._player = mpv.MPV(
            wid=str(wid),
            hwdec="auto-safe",
            keep_open="yes",
            idle="yes",
            osc=False,
            input_default_bindings=False,
            input_vo_keyboard=False,
            sub_auto="fuzzy",
            cache="yes",
            demuxer_max_bytes="32MiB" if modest else "64MiB",
            demuxer_max_back_bytes="8MiB" if modest else "16MiB",
        )
        self._player.volume = 100

        if on_time is not None:
            self._player.observe_property(
                "time-pos",
                lambda _n, v: on_time(float(v)) if v is not None else None,
            )
        if on_duration is not None:
            self._player.observe_property(
                "duration",
                lambda _n, v: on_duration(float(v)) if v is not None else None,
            )
        if on_pause is not None:
            self._player.observe_property(
                "pause", lambda _n, v: on_pause(bool(v))
            )
        if on_end is not None:
            self._player.event_callback("end-file")(
                lambda event: on_end()
                if event.as_dict().get("reason") == "eof"
                else None
            )
        if on_file_loaded is not None:
            self._player.event_callback("file-loaded")(
                lambda _event: on_file_loaded()
            )

    def load(self, filepath):
        self._player.play(str(filepath))
        self._player.pause = False

    def toggle_pause(self):
        self._player.pause = not self._player.pause
        return bool(self._player.pause)

    def pause(self):
        self._player.pause = True

    def position(self):
        return float(self._player.time_pos or 0)

    def duration(self):
        return float(self._player.duration or 0)

    def seek_absolute(self, seconds):
        self._player.seek(seconds, reference="absolute")

    def seek_relative(self, offset):
        self._player.seek(offset, reference="relative")

    def set_volume(self, volume):
        self._player.volume = max(0, min(100, int(volume)))

    def volume(self):
        return int(self._player.volume or 0)

    def toggle_mute(self):
        self._player.mute = not self._player.mute
        return bool(self._player.mute)

    def set_speed(self, speed):
        self._player.speed = float(speed)

    @staticmethod
    def _track_id(value):
        # aid/sid valent False ou "no" quand la piste est désactivée :
        # bool est une sous-classe de int, il faut le tester en premier.
        if isinstance(value, bool) or value in (None, "no"):
            return None
        try:
            return int(value)
        except (TypeError, ValueError):
            return None

    def get_tracks(self) -> tuple[list, list, int | None, int | None]:
        """Retourne (pistes audio, pistes sous-titres, aid, sid)."""
        audio, subs = [], []
        for track in self._player.track_list or []:
            if track.get("type") == "audio":
                audio.append(track)
            elif track.get("type") == "sub":
                subs.append(track)
        return (audio, subs,
                self._track_id(self._player.aid),
                self._track_id(self._player.sid))

    def set_audio_track(self, track_id):
        self._player.aid = "no" if track_id is None else int(track_id)

    def set_subtitle_track(self, track_id):
        self._player.sid = "no" if track_id is None else int(track_id)

    def add_subtitle_file(self, filepath):
        self._player.sub_add(str(filepath))

    def media_info(self):
        p = self._player
        return {
            "width": p.width or 0,
            "height": p.height or 0,
            "video_codec": p.video_codec or "inconnu",
            "audio_codec": p.audio_codec or "inconnu",
        }

    def shutdown(self):
        try:
            self._player.terminate()
        except Exception:
            pass
