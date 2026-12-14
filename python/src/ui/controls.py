"""Pilule flottante de Pandia, façon IINA : icônes, menu engrenage."""

from PySide6.QtCore import QPointF, QRectF, QSize, Qt, Signal
from PySide6.QtGui import (QAction, QActionGroup, QColor, QFont, QIcon,
                           QPainter, QPen, QPixmap, QPolygonF)
from PySide6.QtWidgets import (
    QHBoxLayout, QLabel, QMenu, QPushButton, QSlider, QVBoxLayout, QWidget,
)

SPEEDS = [0.5, 0.75, 1.0, 1.25, 1.5, 2.0]


def format_time(seconds):
    if not seconds or seconds < 0:
        return "00:00"
    total = int(seconds)
    hours, rest = divmod(total, 3600)
    minutes, secs = divmod(rest, 60)
    if hours:
        return f"{hours:02d}:{minutes:02d}:{secs:02d}"
    return f"{minutes:02d}:{secs:02d}"


_LANGUAGES = {
    "fr": "Français", "fra": "Français", "fre": "Français",
    "en": "Anglais", "eng": "Anglais",
    "ar": "Arabe", "ara": "Arabe",
    "es": "Espagnol", "spa": "Espagnol",
    "de": "Allemand", "deu": "Allemand", "ger": "Allemand",
    "it": "Italien", "ita": "Italien",
    "pt": "Portugais", "por": "Portugais",
    "nl": "Néerlandais", "nld": "Néerlandais", "dut": "Néerlandais",
    "ja": "Japonais", "jpn": "Japonais",
    "ko": "Coréen", "kor": "Coréen",
    "zh": "Chinois", "zho": "Chinois", "chi": "Chinois",
    "ru": "Russe", "rus": "Russe",
    "tr": "Turc", "tur": "Turc",
    "pl": "Polonais", "pol": "Polonais",
    "und": None, "unknown": None,
}

_TITLE_LANGUAGES = (
    (("vff", "vfq", "french", "français", "francais"), "Français"),
    (("english", "anglais"), "Anglais"),
    (("arabic", "arabe"), "Arabe"),
    (("spanish", "espagnol"), "Espagnol"),
    (("german", "allemand"), "Allemand"),
    (("italian", "italien"), "Italien"),
)


def _track_label(track, fallback):
    """Libellé simple : langue d'abord, type de piste ensuite.

    Le titre brut du fichier (ex. « Full SRT ») passe après la langue
    déclarée dans les métadonnées (ex. « Français · Complet »), pour
    que le choix soit lisible d'un coup d'œil.
    """
    title = str(track.get("title") or "").strip()
    lang_code = str(track.get("lang") or "").strip().lower()
    language = _LANGUAGES.get(lang_code)
    if language is None and lang_code and lang_code not in _LANGUAGES:
        language = lang_code.upper()
    if language is None:
        lowered = title.lower()
        for keywords, name in _TITLE_LANGUAGES:
            if any(word in lowered for word in keywords):
                language = name
                break

    lowered = title.lower()
    if "forced" in lowered or track.get("forced"):
        variant = "Forcé"
    elif "sdh" in lowered:
        variant = "SDH"
    elif "full" in lowered:
        variant = "Complet"
    elif "commentary" in lowered or "commentaire" in lowered:
        variant = "Commentaires"
    else:
        variant = None

    if track.get("type") == "audio":
        # Audio : langue + format, ex. « Français · Dolby Digital 5.1 ».
        detail = title
        for word in ("VFF", "VFQ", "ENG", "FRA", "FRE"):
            detail = detail.replace(word, "").strip(" -·")
        parts = [language or detail or fallback]
        if detail and detail.lower() not in parts[0].lower():
            parts.append(detail)
        elif track.get("codec"):
            parts.append(str(track["codec"]).upper())
        return " · ".join(parts)

    # Sous-titres : langue + type, sans le codec technique.
    parts = [language or "Langue inconnue"]
    if variant:
        parts.append(variant)
    elif title and language is None:
        parts.append(title)
    return " · ".join(parts)

def _icon(name):
    """Icône blanche dessinée (aucun emoji, aucun fichier à charger)."""
    pix = QPixmap(48, 48)
    pix.fill(Qt.transparent)
    pen = QPen(QColor(255, 255, 255), 3.4)
    pen.setCapStyle(Qt.RoundCap); pen.setJoinStyle(Qt.RoundJoin)
    pt = QPainter(pix); pt.setRenderHint(QPainter.Antialiasing)
    pt.setPen(pen); pt.setBrush(QColor(255, 255, 255))
    if name == "play":
        pt.drawPolygon(QPolygonF([QPointF(17, 12), QPointF(17, 36), QPointF(37, 24)]))
    elif name == "pause":
        pt.setPen(Qt.NoPen); pt.drawRoundedRect(14, 12, 7, 24, 2, 2)
        pt.drawRoundedRect(27, 12, 7, 24, 2, 2)
    elif name in ("back10", "forward10"):
        pt.setBrush(Qt.NoBrush)
        pt.drawArc(QRectF(9, 10, 30, 30), 55 * 16, 290 * 16)
        if name == "back10":
            pt.drawPolyline(QPolygonF([QPointF(8, 12), QPointF(13, 22), QPointF(23, 17)]))
        else:
            pt.drawPolyline(QPolygonF([QPointF(40, 12), QPointF(35, 22), QPointF(25, 17)]))
        pt.setFont(QFont("Segoe UI", 13, QFont.Bold))
        pt.drawText(QRectF(12, 17, 24, 16), Qt.AlignCenter, "10")
    elif name == "volume":
        pt.drawPolygon(QPolygonF([QPointF(8, 20), QPointF(15, 20), QPointF(26, 11),
                                   QPointF(26, 37), QPointF(15, 28), QPointF(8, 28)]))
        pt.setBrush(Qt.NoBrush)
        pt.drawArc(QRectF(24, 16, 14, 16), -55 * 16, 110 * 16)
        pt.drawArc(QRectF(27, 12, 16, 24), -55 * 16, 110 * 16)
    elif name == "gear":
        import math
        teeth = QPolygonF()
        for i in range(16):
            r = 19 if i % 2 == 0 else 14.5
            a = math.pi * i / 8
            teeth.append(QPointF(24 + r * math.cos(a), 24 + r * math.sin(a)))
        pt.setPen(Qt.NoPen); pt.drawPolygon(teeth)
        pt.setBrush(QColor(38, 38, 46)); pt.drawEllipse(QRectF(18, 18, 12, 12))
    elif name == "fullscreen":
        pt.setBrush(Qt.NoBrush)
        for pts in (((10,18),(10,10),(18,10)), ((30,10),(38,10),(38,18)),
                    ((38,30),(38,38),(30,38)), ((18,38),(10,38),(10,30))):
            pt.drawPolyline(QPolygonF([QPointF(x, y) for x, y in pts]))
    elif name == "list":
        for y in (15, 24, 33):
            pt.setPen(Qt.NoPen); pt.drawEllipse(QPointF(12, y), 2.4, 2.4)
            pt.setPen(pen); pt.drawLine(20, y, 38, y)
    pt.end()
    return QIcon(pix)


class ControlBar(QWidget):
    """Petite pilule translucide superposée à la vidéo (fenêtre Qt.Tool).

    Volume à gauche, -10 s/lecture/+10 s au centre, plein écran,
    engrenage et liste à droite, progression en dessous. Tout le reste (audio,
    sous-titres, vitesse, thème, ouverture, plein écran, réglages) vit
    dans le menu engrenage : aucun texte permanent, aucun doublon.
    Semi-transparence simple, aucun flou temps réel.
    """
    open_clicked = Signal()
    open_folder_clicked = Signal()
    play_pause_clicked = Signal()
    seek_relative_requested = Signal(float)
    seek_requested = Signal(float)
    volume_changed = Signal(int)
    mute_clicked = Signal()
    fullscreen_clicked = Signal()
    sidebar_clicked = Signal()
    settings_clicked = Signal()
    theme_selected = Signal(str)
    speed_changed = Signal(float)
    audio_track_changed = Signal(object)
    subtitle_track_changed = Signal(object)
    add_subtitle_clicked = Signal()
    menu_open_changed = Signal(bool)

    def __init__(self, parent=None):
        super().__init__(parent)
        self.setObjectName("controlBar")
        self.setWindowFlags(Qt.Tool | Qt.FramelessWindowHint
                            | Qt.WindowDoesNotAcceptFocus)
        self.setAttribute(Qt.WA_TranslucentBackground)
        self.setAttribute(Qt.WA_ShowWithoutActivating)
        self.setFixedHeight(92)
        self._duration = 0.0
        self._seeking = False
        self._audio_tracks, self._sub_tracks = [], []
        self._aid = self._sid = None
        self._speed = 1.0
        self._theme = "dark"
        self.menu_open = False

        def btn(icon, signal, tip):
            b = QPushButton()
            b.setObjectName("iconButton")
            b.setIcon(_icon(icon)); b.setIconSize(QSize(26, 26))
            b.setToolTip(tip)
            b.clicked.connect(signal.emit)
            return b

        self.btn_mute = btn("volume", self.mute_clicked, "Muet (M)")
        self.slider_volume = QSlider(Qt.Horizontal)
        self.slider_volume.setRange(0, 100)
        self.slider_volume.setValue(100)
        self.slider_volume.setFixedWidth(80)
        self.slider_volume.setToolTip("Volume")
        self.slider_volume.valueChanged.connect(self.volume_changed.emit)
        self.btn_back = QPushButton(); self.btn_back.setObjectName("iconButton")
        self.btn_back.setIcon(_icon("back10")); self.btn_back.setIconSize(QSize(30, 30)); self.btn_back.setToolTip("Reculer de 10 secondes")
        self.btn_back.clicked.connect(lambda: self.seek_relative_requested.emit(-10.0))
        self.btn_play = btn("play", self.play_pause_clicked,
                            "Lecture / Pause (Espace)")
        self.btn_play.setObjectName("playButton")
        self.btn_forward = QPushButton(); self.btn_forward.setObjectName("iconButton")
        self.btn_forward.setIcon(_icon("forward10")); self.btn_forward.setIconSize(QSize(30, 30)); self.btn_forward.setToolTip("Avancer de 10 secondes")
        self.btn_forward.clicked.connect(lambda: self.seek_relative_requested.emit(10.0))
        self.btn_fullscreen = btn("fullscreen", self.fullscreen_clicked,
                                  "Plein écran (F)")
        self.btn_gear = QPushButton(); self.btn_gear.setIcon(_icon("gear")); self.btn_gear.setIconSize(QSize(24, 24))
        self.btn_gear.setObjectName("iconButton")
        self.btn_gear.setToolTip("Audio, sous-titres, vitesse, réglages")
        self._gear_menu = QMenu(self.btn_gear)
        self._gear_menu.aboutToShow.connect(self._build_gear_menu)
        self._gear_menu.aboutToShow.connect(lambda: self._set_menu_open(True))
        self._gear_menu.aboutToHide.connect(lambda: self._set_menu_open(False))
        self.btn_gear.setMenu(self._gear_menu)
        self.btn_sidebar = btn("list", self.sidebar_clicked,
                               "Playlist / Bibliothèque / Réglages (L)")

        row = QHBoxLayout()
        row.setSpacing(4)
        row.addWidget(self.btn_mute)
        row.addWidget(self.slider_volume)
        row.addStretch()
        for w in (self.btn_back, self.btn_play, self.btn_forward):
            row.addWidget(w)
        row.addStretch()
        row.addWidget(self.btn_fullscreen)
        row.addWidget(self.btn_gear)
        row.addWidget(self.btn_sidebar)

        self.lbl_current = QLabel("00:00")
        self.lbl_current.setObjectName("timeLabel")
        self.lbl_total = QLabel("00:00")
        self.lbl_total.setObjectName("timeLabel")
        self.slider_progress = QSlider(Qt.Horizontal)
        self.slider_progress.setRange(0, 1000)
        self.slider_progress.sliderPressed.connect(
            lambda: setattr(self, "_seeking", True))
        self.slider_progress.sliderReleased.connect(self._seek_end)
        time_row = QHBoxLayout()
        time_row.addWidget(self.lbl_current)
        time_row.addWidget(self.slider_progress, 1)
        time_row.addWidget(self.lbl_total)

        layout = QVBoxLayout(self)
        layout.setContentsMargins(18, 8, 18, 10)
        layout.setSpacing(2)
        layout.addLayout(row)
        layout.addLayout(time_row)

    def paintEvent(self, event):
        """Verre translucide visible, sans flou temps réel coûteux."""
        pt = QPainter(self); pt.setRenderHint(QPainter.Antialiasing)
        pt.setBrush(QColor(38, 38, 46, 172))
        pt.setPen(QPen(QColor(255, 255, 255, 64), 1))
        pt.drawRoundedRect(QRectF(0.5, 0.5, self.width() - 1, self.height() - 1), 24, 24)
        pt.end()

    def show_context_menu(self, global_pos):
        """Même menu que l'engrenage, au clic droit sur le film."""
        self._gear_menu.popup(global_pos)

    # --- menu engrenage (reconstruit à l'ouverture, coût négligeable) ---
    def _set_menu_open(self, open_):
        self.menu_open = open_
        self.menu_open_changed.emit(open_)

    def _checked_menu(self, menu, items, current, signal):
        group = QActionGroup(menu)
        for label, value in items:
            action = QAction(label, menu, checkable=True)
            action.setChecked(value == current)
            action.triggered.connect(
                lambda _c=False, v=value: signal.emit(v))
            group.addAction(action)
            menu.addAction(action)

    def _track_items(self, tracks, off_label):
        return [(off_label, None)] + [
            (_track_label(t, f"Piste {t.get('id')}"), t.get("id"))
            for t in tracks]

    def _build_gear_menu(self):
        menu = self._gear_menu
        menu.clear()
        audio = menu.addMenu("Audio")
        self._checked_menu(audio, self._track_items(self._audio_tracks,
                           "Aucun audio"), self._aid,
                           self.audio_track_changed)
        subs = menu.addMenu("Sous-titres")
        self._checked_menu(subs, self._track_items(self._sub_tracks,
                           "Sans sous-titres"), self._sid,
                           self.subtitle_track_changed)
        subs.addSeparator()
        add = QAction("+ Sous-titres externes…", subs)
        add.triggered.connect(self.add_subtitle_clicked.emit)
        subs.addAction(add)
        speed = menu.addMenu("Vitesse")
        self._checked_menu(speed, [(f"{s:g}×", s) for s in SPEEDS],
                           self._speed, self._set_speed_signal)
        theme = menu.addMenu("Thème")
        self._checked_menu(theme, [("Sombre", "dark"), ("Clair", "light"),
                           ("Auto (Windows)", "auto")], self._theme,
                           self.theme_selected)
        menu.addSeparator()
        for label, signal in (("Ouvrir un fichier…", self.open_clicked),
                              ("Ouvrir un dossier…", self.open_folder_clicked),
                              ("Plein écran", self.fullscreen_clicked),
                              ("Réglages…", self.settings_clicked)):
            action = QAction(label, menu)
            action.triggered.connect(signal.emit)
            menu.addAction(action)

    def _set_speed_signal(self, speed):
        self._speed = speed
        self.speed_changed.emit(float(speed))

    # --- état ------------------------------------------------------------
    def _seek_end(self):
        self._seeking = False
        if self._duration > 0:
            self.seek_requested.emit(
                self.slider_progress.value() / 1000.0 * self._duration)

    def set_duration(self, duration):
        self._duration = duration
        self.lbl_total.setText(format_time(duration))

    def set_position(self, position):
        self.lbl_current.setText(format_time(position))
        if not self._seeking and self._duration > 0:
            self.slider_progress.setValue(
                int(position / self._duration * 1000))

    def set_paused(self, paused):
        self.btn_play.setIcon(_icon("play" if paused else "pause"))

    def set_theme(self, theme):
        self._theme = theme if theme in ("dark", "light", "auto") else "dark"

    def set_volume(self, volume):
        self.slider_volume.setValue(max(0, min(100, int(volume))))

    def set_tracks(self, audio_tracks, subtitle_tracks, aid, sid):
        self._audio_tracks, self._sub_tracks = audio_tracks, subtitle_tracks
        self._aid, self._sid = aid, sid
