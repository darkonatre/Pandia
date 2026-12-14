"""Écran d'accueil de Pandia, affiché sans vidéo.

Le panda y est grand et intégré (coins arrondis, pas un petit carré) ;
il disparaît dès qu'une vidéo démarre, remplacé par l'image bord à bord.
"""

from pathlib import Path

from PySide6.QtCore import Qt, Signal
from PySide6.QtGui import QBitmap, QPainter, QPixmap
from PySide6.QtWidgets import (
    QHBoxLayout, QLabel, QListWidget, QListWidgetItem, QPushButton,
    QVBoxLayout, QWidget,
)

from src.engine import _assets_dir

PANDA_SIZE = 220


def _rounded_panda() -> QPixmap | None:
    """Logo panda aux coins arrondis, calculé une seule fois au démarrage."""
    path = _assets_dir() / "panda_logo.png"
    if not path.is_file():
        return None
    pixmap = QPixmap(str(path)).scaled(
        PANDA_SIZE, PANDA_SIZE, Qt.KeepAspectRatio, Qt.SmoothTransformation)
    mask = QBitmap(pixmap.size())
    mask.fill(Qt.color0)
    painter = QPainter(mask)
    painter.setBrush(Qt.color1)
    painter.setPen(Qt.NoPen)
    painter.drawRoundedRect(mask.rect(), 48, 48)
    painter.end()
    pixmap.setMask(mask)
    return pixmap


class HomeScreen(QWidget):
    library_clicked = Signal()
    settings_clicked = Signal()
    list_clicked = Signal()
    open_clicked = Signal()
    open_folder_clicked = Signal()
    recent_activated = Signal(str)

    def __init__(self, parent=None):
        super().__init__(parent)
        self.setObjectName("homeScreen")

        panda = QLabel()
        panda.setAlignment(Qt.AlignCenter)
        pixmap = _rounded_panda()
        if pixmap is not None:
            panda.setPixmap(pixmap)
        else:
            panda.setText("🐼")
            panda.setStyleSheet("font-size: 120px;")

        title = QLabel("Pandia")
        title.setObjectName("homeTitle")
        title.setAlignment(Qt.AlignCenter)
        subtitle = QLabel("Vos vidéos, simplement.")
        subtitle.setObjectName("homeSubtitle")
        subtitle.setAlignment(Qt.AlignCenter)

        buttons = QHBoxLayout()
        buttons.setSpacing(10)
        for text, signal in (("Bibliothèque", self.library_clicked),
                             ("Ouvrir un fichier", self.open_clicked),
                             ("Ouvrir un dossier", self.open_folder_clicked)):
            button = QPushButton(text)
            button.setObjectName("homeButton")
            button.clicked.connect(signal.emit)
            buttons.addWidget(button)
        buttons_row = QWidget()
        buttons_row.setLayout(buttons)

        self.recents = QListWidget()
        self.recents.setObjectName("homeRecents")
        self.recents.itemDoubleClicked.connect(
            lambda item: self.recent_activated.emit(item.data(Qt.UserRole)))
        self.recents.hide()

        icons = QHBoxLayout()
        icons.addStretch()
        for text, signal, tip in (("⚙", self.settings_clicked, "Réglages"),
                                  ("☰", self.list_clicked, "Playlist")):
            button = QPushButton(text)
            button.setObjectName("iconButton")
            button.setToolTip(tip)
            button.clicked.connect(signal.emit)
            icons.addWidget(button)

        layout = QVBoxLayout(self)
        layout.setContentsMargins(40, 16, 40, 24)
        layout.setSpacing(14)
        layout.addLayout(icons)
        layout.addStretch()
        layout.addWidget(panda, alignment=Qt.AlignCenter)
        layout.addWidget(title)
        layout.addWidget(subtitle)
        layout.addWidget(buttons_row, alignment=Qt.AlignCenter)
        layout.addWidget(self.recents)
        layout.addStretch()

    def set_recents(self, entries):
        """Récents simples (5 max), double-clic pour reprendre."""
        self.recents.clear()
        for entry in entries[:5]:
            name = Path(entry['path']).stem.replace('.', ' ')
            item = QListWidgetItem(f"↺  {name}")
            item.setData(Qt.UserRole, entry["path"])
            item.setToolTip(entry["path"])
            self.recents.addItem(item)
        self.recents.setFixedHeight(16 + 36 * self.recents.count())
        self.recents.setVisible(self.recents.count() > 0)
