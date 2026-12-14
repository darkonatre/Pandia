"""Panneau latéral : Playlist / Bibliothèque / Réglages.

Remplace l'ancien panneau playlist (supprimé). Le scan bibliothèque
tourne dans un fil séparé, par lots, annulable, sans bloquer l'UI.
"""

import os
from pathlib import Path

from PySide6.QtCore import Qt, QThread, Signal
from PySide6.QtGui import QIcon
from PySide6.QtWidgets import (
    QCheckBox, QComboBox, QHBoxLayout, QLabel, QLineEdit, QListWidget,
    QListWidgetItem, QPushButton, QTabWidget, QVBoxLayout, QWidget,
)

from src.storage import VIDEO_EXTENSIONS, path_key

# Dossiers système jamais scannés (légèreté + sécurité).
EXCLUDED_DIRS = {"windows", "program files", "program files (x86)",
                 "programdata", "$recycle.bin", "system volume information",
                 "appdata", "recovery", ".git", "node_modules", "venv"}


class LibraryScanWorker(QThread):
    """Scan récursif de dossiers/disques, émis par lots de 200."""
    batch_found = Signal(list)     # [{path, name, size, mtime}]
    progress = Signal(int)         # nombre total trouvé jusqu'ici
    scan_finished = Signal(bool)   # True si terminé, False si annulé

    def __init__(self, folders, parent=None):
        super().__init__(parent)
        self._folders = [str(f) for f in folders]

    def run(self):
        batch, total = [], 0
        for folder in self._folders:
            for dirpath, dirs, files in os.walk(folder):
                dirs[:] = [d for d in dirs if d.lower() not in EXCLUDED_DIRS]
                for name in files:
                    if Path(name).suffix.lower() not in VIDEO_EXTENSIONS:
                        continue
                    path = Path(dirpath) / name
                    try:
                        stat = path.stat()
                    except OSError:
                        continue
                    batch.append({"path": str(path), "name": name,
                                  "size": stat.st_size, "mtime": stat.st_mtime})
                    total += 1
                    if len(batch) >= 200:
                        self.batch_found.emit(batch)
                        self.progress.emit(total)
                        batch = []
                if self.isInterruptionRequested():
                    if batch:
                        self.batch_found.emit(batch)
                    self.scan_finished.emit(False)
                    return
        if batch:
            self.batch_found.emit(batch)
            self.progress.emit(total)
        self.scan_finished.emit(True)


class PlaylistTab(QWidget):
    """Playlist de lecture (comportement validé aux étapes 1/2)."""
    item_activated = Signal(int)

    def __init__(self, parent=None):
        super().__init__(parent)
        self._paths: list[Path] = []
        self._keys: set[str] = set()  # dédoublonnage O(1)
        self.list_widget = QListWidget()
        self.list_widget.setHorizontalScrollBarPolicy(Qt.ScrollBarAlwaysOff)
        self.list_widget.setTextElideMode(Qt.ElideMiddle)
        self.list_widget.itemDoubleClicked.connect(
            lambda item: self.item_activated.emit(self.list_widget.row(item)))
        layout = QVBoxLayout(self)
        layout.setContentsMargins(8, 8, 8, 8)
        layout.addWidget(self.list_widget)

    def add_paths(self, paths) -> int:
        """Ajoute les chemins non présents ; index du 1er ajouté (-1 sinon)."""
        first_new = -1
        for raw in paths:
            path = Path(raw)
            key = path_key(path)
            if key in self._keys:
                continue
            self._keys.add(key)
            if first_new < 0:
                first_new = len(self._paths)
            self._paths.append(path)
            self.list_widget.addItem(QListWidgetItem(path.name))
        return first_new

    def count(self) -> int:
        return len(self._paths)

    def path_at(self, index: int):
        return self._paths[index] if 0 <= index < len(self._paths) else None

    def set_current(self, index: int):
        if 0 <= index < self.list_widget.count():
            self.list_widget.setCurrentRow(index)


class LibraryTab(QWidget):
    """Bibliothèque SSD/HDD : recherche, récents, lecture en un clic."""
    video_activated = Signal(str)
    add_folder_clicked = Signal()
    scan_cancel_clicked = Signal()
    search_changed = Signal(str)

    def __init__(self, parent=None):
        super().__init__(parent)
        self.search = QLineEdit()
        self.search.setPlaceholderText("Rechercher une vidéo…")
        self.search.setClearButtonEnabled(True)
        self.search.textChanged.connect(self.search_changed.emit)

        self.btn_add_folder = QPushButton("Ajouter un dossier / disque")
        self.btn_add_folder.clicked.connect(self.add_folder_clicked.emit)
        self.btn_cancel = QPushButton("Arrêter le scan")
        self.btn_cancel.clicked.connect(self.scan_cancel_clicked.emit)
        self.btn_cancel.hide()
        self.lbl_status = QLabel("Aucun dossier ajouté pour l'instant.")
        self.lbl_status.setWordWrap(True)

        self.list_widget = QListWidget()
        self.list_widget.setHorizontalScrollBarPolicy(Qt.ScrollBarAlwaysOff)
        self.list_widget.setTextElideMode(Qt.ElideMiddle)
        self.list_widget.itemDoubleClicked.connect(
            lambda item: self.video_activated.emit(item.data(Qt.UserRole)))

        layout = QVBoxLayout(self)
        layout.setContentsMargins(8, 8, 8, 8)
        layout.addWidget(self.search)
        layout.addWidget(self.btn_add_folder)
        layout.addWidget(self.btn_cancel)
        layout.addWidget(self.lbl_status)
        layout.addWidget(self.list_widget, 1)

    def set_items(self, entries, recents=()):
        """Re-rendu complet, appelé de façon groupée (jamais par fichier)."""
        self.list_widget.clear()
        if recents:
            header = QListWidgetItem("— Récents —")
            header.setFlags(Qt.NoItemFlags)
            self.list_widget.addItem(header)
            for entry in recents:
                item = QListWidgetItem(Path(entry["path"]).name)
                item.setData(Qt.UserRole, entry["path"])
                self.list_widget.addItem(item)
        if entries:
            header = QListWidgetItem("— Bibliothèque —")
            header.setFlags(Qt.NoItemFlags)
            self.list_widget.addItem(header)
            for entry in entries:
                item = QListWidgetItem(entry["name"])
                item.setData(Qt.UserRole, entry["path"])
                item.setToolTip(entry["path"])
                self.list_widget.addItem(item)

    def set_thumbnail(self, video_path, thumb_path):
        for i in range(self.list_widget.count()):
            item = self.list_widget.item(i)
            if item.data(Qt.UserRole) == video_path:
                item.setIcon(QIcon(thumb_path))
                return

    def set_scanning(self, scanning, found=0):
        self.btn_cancel.setVisible(scanning)
        self.btn_add_folder.setEnabled(not scanning)
        if scanning:
            self.lbl_status.setText(f"Scan en cours… {found} vidéo(s) trouvée(s).")


class SettingsTab(QWidget):
    """Réglages simples, sauvegardés immédiatement."""
    setting_changed = Signal(str, object)  # nom, valeur
    clear_history_clicked = Signal()

    def __init__(self, storage, parent=None):
        super().__init__(parent)
        layout = QVBoxLayout(self)
        layout.setContentsMargins(12, 12, 12, 12)
        layout.setSpacing(10)

        def combo(label, name, options):
            layout.addWidget(QLabel(label))
            box = QComboBox()
            for text, value in options:
                box.addItem(text, value)
            index = box.findData(storage.get(name))
            box.setCurrentIndex(max(0, index))
            box.currentIndexChanged.connect(
                lambda _i, b=box, n=name: self.setting_changed.emit(n, b.currentData()))
            layout.addWidget(box)
            return box

        def check(label, name):
            box = QCheckBox(label)
            box.setChecked(bool(storage.get(name)))
            box.toggled.connect(
                lambda value, n=name: self.setting_changed.emit(n, bool(value)))
            layout.addWidget(box)
            return box

        combo("Thème", "theme",
              [("Sombre", "dark"), ("Clair", "light"), ("Auto (Windows)", "auto")])
        combo("Quand je clique sur la croix pour fermer", "close_behavior",
              [("Fermer complètement le logiciel", "quit"),
               ("Réduire dans la zone de notification", "tray")])
        combo("Mode machine modeste", "modest_mode",
              [("Automatique", "auto"), ("Toujours activé", "on"),
               ("Désactivé", "off")])
        check("Animations fluides", "animations")
        check("Vignettes de la bibliothèque (plus lourd)", "thumbnails")

        btn_clear = QPushButton("Effacer l'historique et les reprises")
        btn_clear.clicked.connect(self.clear_history_clicked.emit)
        layout.addWidget(btn_clear)
        layout.addStretch()


class Sidebar(QTabWidget):
    """Panneau latéral complet, remplace l'ancien panneau playlist."""

    def __init__(self, storage, parent=None):
        super().__init__(parent)
        self.setObjectName("sidebar")
        self.playlist = PlaylistTab()
        self.library = LibraryTab()
        self.settings = SettingsTab(storage)
        self.addTab(self.playlist, "Playlist")
        self.addTab(self.library, "Bibliothèque")
        self.addTab(self.settings, "Réglages")
        self.setMinimumWidth(280)
