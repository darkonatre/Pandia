"""Fenêtre principale de Pandia : accueil, vidéo, contrôleur, panneau.

Ordre de construction important : stockage, conteneur vidéo, moteur,
puis interface — aucun signal n'est connecté au moteur avant sa création.
"""

from pathlib import Path

from PySide6.QtCore import Qt, QTimer, Signal
from PySide6.QtGui import QAction, QCursor, QIcon, QKeySequence, QShortcut
from PySide6.QtWidgets import (
    QApplication, QFileDialog, QFrame, QMainWindow, QMenu, QMessageBox,
    QSplitter, QStackedWidget,
    QSystemTrayIcon, QVBoxLayout, QWidget,
)

from src.engine import VideoEngine, _assets_dir
from src.storage import SUBTITLE_EXTENSIONS, VIDEO_EXTENSIONS, Storage
from src.styles import theme_stylesheet
from src.animations import AnimationController
from src.ui.controls import ControlBar
from src.ui.home import HomeScreen
from src.ui.sidebar import LibraryScanWorker, Sidebar
from src.ui.thumbnails import ThumbnailWorker, thumbnail_path

SIDEBAR_WIDTH = 340
CHROME_HIDE_MS = 2500  # masquage de la pilule pendant la lecture


class VideoContainer(QFrame):
    double_clicked = Signal()

    def mouseDoubleClickEvent(self, event):
        self.double_clicked.emit()
        super().mouseDoubleClickEvent(event)


class MainWindow(QMainWindow):
    time_updated = Signal(float)
    duration_updated = Signal(float)
    pause_updated = Signal(bool)
    end_of_file = Signal()
    file_loaded = Signal()

    def __init__(self):
        super().__init__()
        # État d'abord : Windows peut envoyer changeEvent dès setWindowTitle.
        self._has_media = False
        self._paused = True
        self._chrome_visible = True
        self.controls = None
        self._right_down = False
        self.setWindowTitle("Pandia")
        self.resize(1200, 740)
        self.setAcceptDrops(True)
        icon = _assets_dir() / "panda_logo.png"
        if icon.is_file():
            self.setWindowIcon(QIcon(str(icon)))
        app = QApplication.instance()
        if app is not None:
            app.setQuitOnLastWindowClosed(False)  # le tray peut garder l'app

        self.storage = Storage()
        self.animator = AnimationController()
        self.animator.configure(bool(self.storage.get("animations")),
                                self.storage.modest_active())
        self._current_index = -1
        self._current_path = None
        self._pending_resume = 0.0
        self._scan_worker = None
        self._scan_mode = None  # "playlist" | "library"
        self._thumb_worker = None
        self._quitting = False
        self._tray = None
        self._last_cursor = None

        # 1) conteneur vidéo, 2) moteur, 3) interface.
        self.video_container = VideoContainer()
        self.video_container.setStyleSheet("background-color: #000000;")
        self.video_container.setAttribute(Qt.WA_NativeWindow, True)
        self.video_container.setAttribute(Qt.WA_DontCreateNativeAncestors, True)
        self.video_container.double_clicked.connect(self.toggle_fullscreen)

        self._setup_engine()
        self._setup_ui()
        self._setup_shortcuts()
        self._setup_tray()
        self._apply_theme()
        self._refresh_library()

        self._save_timer = QTimer(self)
        self._save_timer.setInterval(5000)
        self._save_timer.timeout.connect(self._save_playback)
        self._save_timer.start()

        self._library_refresh_timer = QTimer(self)
        self._library_refresh_timer.setSingleShot(True)
        self._library_refresh_timer.setInterval(400)  # re-rendu groupé
        self._library_refresh_timer.timeout.connect(self._refresh_library)

        # Auto-masquage : échéance + surveillance du curseur. Le widget
        # vidéo natif libmpv capte la souris sous Windows, donc on suit
        # la position du curseur (300 ms, seulement pendant la lecture)
        # plutôt que les événements Qt, qui n'arriveraient pas.
        self._chrome_timer = QTimer(self)
        self._chrome_timer.setSingleShot(True)
        self._chrome_timer.setInterval(CHROME_HIDE_MS)
        self._chrome_timer.timeout.connect(lambda: self._set_chrome_visible(False))
        self._cursor_timer = QTimer(self)
        self._cursor_timer.setInterval(300)
        self._cursor_timer.timeout.connect(self._watch_cursor)

    # --- construction --------------------------------------------------
    def _setup_engine(self):
        self.engine = VideoEngine(
            wid=int(self.video_container.winId()),
            on_time=self.time_updated.emit,
            on_duration=self.duration_updated.emit,
            on_pause=self.pause_updated.emit,
            on_end=self.end_of_file.emit,
            on_file_loaded=self.file_loaded.emit,
            modest=self.storage.modest_active(),
        )
        self.end_of_file.connect(self.play_next)
        self.file_loaded.connect(self._on_file_loaded)

    def _setup_ui(self):
        self.controls = ControlBar(self)  # pilule superposée à la vidéo
        c = self.controls
        c.open_clicked.connect(self.open_files_dialog)
        c.open_folder_clicked.connect(self.open_folder_dialog)
        c.play_pause_clicked.connect(self.toggle_play_pause)
        c.seek_relative_requested.connect(self.engine.seek_relative)
        c.seek_requested.connect(self.engine.seek_absolute)
        c.volume_changed.connect(self._on_volume_changed)
        c.mute_clicked.connect(self.engine.toggle_mute)
        c.fullscreen_clicked.connect(self.toggle_fullscreen)
        c.sidebar_clicked.connect(lambda: self._toggle_sidebar(0))
        c.settings_clicked.connect(lambda: self._toggle_sidebar(2))
        c.theme_selected.connect(self._select_theme)
        c.speed_changed.connect(self.engine.set_speed)
        c.audio_track_changed.connect(self.engine.set_audio_track)
        c.subtitle_track_changed.connect(self.engine.set_subtitle_track)
        c.add_subtitle_clicked.connect(self.add_subtitle_dialog)
        c.menu_open_changed.connect(self._on_menu_open_changed)
        volume = int(self.storage.get("volume") or 100)
        self.engine.set_volume(volume)
        c.set_volume(volume)

        # Accueil (panda) ou vidéo : jamais les deux.
        self.home = HomeScreen()
        self.home.library_clicked.connect(lambda: self._toggle_sidebar(1))
        self.home.settings_clicked.connect(lambda: self._toggle_sidebar(2))
        self.home.list_clicked.connect(lambda: self._toggle_sidebar(0))
        self.home.open_clicked.connect(self.open_files_dialog)
        self.home.open_folder_clicked.connect(self.open_folder_dialog)
        self.home.recent_activated.connect(self.play_library_path)
        self.home.set_recents(self.storage.recents())
        self.stack = QStackedWidget()
        self.stack.addWidget(self.home)
        self.stack.addWidget(self.video_container)

        left = QWidget()
        layout = QVBoxLayout(left)
        layout.setContentsMargins(0, 0, 0, 0)
        layout.setSpacing(0)
        layout.addWidget(self.stack, 1)

        self.sidebar = Sidebar(self.storage)
        self.sidebar.playlist.item_activated.connect(self.play_index)
        self.sidebar.library.video_activated.connect(self.play_library_path)
        self.sidebar.library.add_folder_clicked.connect(self.add_library_folder)
        self.sidebar.library.scan_cancel_clicked.connect(self._cancel_scan)
        self.sidebar.library.search_changed.connect(
            lambda _q: self._library_refresh_timer.start())
        self.sidebar.settings.setting_changed.connect(self._on_setting_changed)
        self.sidebar.settings.clear_history_clicked.connect(self._clear_history)
        self.sidebar.currentChanged.connect(
            lambda i: self.animator.fade_tab(self.sidebar.widget(i)))

        self.splitter = QSplitter(Qt.Horizontal)
        self.splitter.addWidget(left)
        self.splitter.addWidget(self.sidebar)
        self.splitter.setStretchFactor(0, 1)
        self.splitter.setStretchFactor(1, 0)
        self.splitter.setSizes([self.width(), 0])
        self.sidebar.hide()
        self.setCentralWidget(self.splitter)

        self.time_updated.connect(self.controls.set_position)
        self.duration_updated.connect(self.controls.set_duration)
        self.pause_updated.connect(self._on_pause_updated)

    def _setup_shortcuts(self):
        bindings = [
            (Qt.Key_Space, self.toggle_play_pause),
            (Qt.Key_Left, lambda: self.engine.seek_relative(-5)),
            (Qt.Key_Right, lambda: self.engine.seek_relative(5)),
            (Qt.Key_Up, lambda: self._change_volume(5)),
            (Qt.Key_Down, lambda: self._change_volume(-5)),
            (Qt.Key_F, self.toggle_fullscreen),
            (Qt.Key_F11, self.toggle_fullscreen),
            (Qt.Key_M, self.engine.toggle_mute),
            (Qt.Key_Escape, self.exit_fullscreen),
            (Qt.Key_N, self.play_next),
            (Qt.Key_P, self.play_previous),
            (Qt.Key_L, lambda: self._toggle_sidebar(0)),
        ]
        for key, action in bindings:
            QShortcut(QKeySequence(key), self, action)

    def _setup_tray(self):
        if not QSystemTrayIcon.isSystemTrayAvailable():
            return
        icon = _assets_dir() / "panda_logo.png"
        self._tray = QSystemTrayIcon(
            QIcon(str(icon)) if icon.is_file() else self.windowIcon(), self)
        self._tray.setToolTip("Pandia")
        menu = QMenu()
        act_open = QAction("Ouvrir", self)
        act_open.triggered.connect(self._restore_from_tray)
        act_pause = QAction("Lecture / Pause", self)
        act_pause.triggered.connect(self.toggle_play_pause)
        act_quit = QAction("Quitter", self)
        act_quit.triggered.connect(self.quit_app)
        menu.addActions([act_open, act_pause])
        menu.addSeparator()
        menu.addAction(act_quit)
        self._tray.setContextMenu(menu)
        self._tray.activated.connect(
            lambda reason: self._restore_from_tray()
            if reason == QSystemTrayIcon.DoubleClick else None)
        if self.storage.get("close_behavior") == "tray":
            self._tray.show()

    # --- thème / réglages ----------------------------------------------
    def _apply_theme(self):
        app = QApplication.instance()
        if app is not None:
            app.setStyleSheet(theme_stylesheet(self.storage.effective_theme()))
        self.controls.set_theme(self.storage.get("theme"))

    def _select_theme(self, theme):
        if theme in ("dark", "light", "auto"):
            self.storage.set("theme", theme)
            self._apply_theme()

    def _on_setting_changed(self, name, value):
        self.storage.set(name, value)
        if name == "theme":
            self._apply_theme()
        elif name in ("animations", "modest_mode"):
            self.animator.configure(bool(self.storage.get("animations")),
                                    self.storage.modest_active())
            self._refresh_library()
        elif name == "thumbnails":
            self._refresh_library()
        elif name == "close_behavior" and self._tray is not None:
            self._tray.setVisible(value == "tray")

    def _clear_history(self):
        self.storage.clear_history()
        self.home.set_recents(())
        self._refresh_library()

    # --- panneau latéral animé ------------------------------------------
    def _toggle_sidebar(self, tab_index):
        self._set_chrome_visible(True)
        if self.sidebar.isVisible() and self.sidebar.currentIndex() == tab_index:
            self._set_sidebar_visible(False)
        else:
            self.sidebar.setCurrentIndex(tab_index)
            self._set_sidebar_visible(True)

    def _set_sidebar_visible(self, show):
        # Instantané + fondu d'onglet : le glissement du splitter laissait
        # des traces fantômes sur l'accueil (vu en vidéo), on le retire.
        total = max(self.splitter.width(), self.width())
        end = SIDEBAR_WIDTH if show else 0
        self.sidebar.setVisible(show)
        self.splitter.setSizes([total - end, end])
        self._place_controls()

    # --- pilule : affichage / auto-masquage ------------------------------
    def _set_chrome_visible(self, show):
        """Pilule seule ; jamais masquée sans vidéo, en pause, menu ouvert."""
        if not show and (not self._has_media or self._paused
                         or self.controls.menu_open):
            return
        if show == self._chrome_visible:
            if show:
                self._arm_chrome_timer()
            return
        self._chrome_visible = show
        if self._has_media and self.isVisible() and not self.isMinimized():
            self._place_controls()
            self.animator.fade(self.controls, show=show, fast=True)
        else:
            self.controls.hide()
        self.setCursor(Qt.ArrowCursor if show else Qt.BlankCursor)
        if show:
            self._arm_chrome_timer()

    def _place_controls(self):
        """Centre la pilule en bas de la vidéo, par-dessus l'image."""
        if not self._has_media:
            return
        geo = self.video_container.geometry()
        origin = self.video_container.mapToGlobal(geo.topLeft() * 0)
        width = max(420, min(660, geo.width() - 32))
        self.controls.setFixedWidth(width)
        x = origin.x() + (geo.width() - width) // 2
        y = origin.y() + geo.height() - self.controls.height() - 22
        self.controls.move(x, y)

    def _arm_chrome_timer(self):
        if self._has_media and not self._paused and not self.controls.menu_open:
            self._chrome_timer.start()
        else:
            self._chrome_timer.stop()

    def _on_menu_open_changed(self, open_):
        if open_:
            self._chrome_timer.stop()
            self._set_chrome_visible(True)
        else:
            self._arm_chrome_timer()

    def _watch_cursor(self):
        pos = QCursor.pos()
        # Clic droit sur le film (le widget natif libmpv capte la souris,
        # donc on suit le bouton ici) : même menu que l'engrenage.
        right = bool(QApplication.mouseButtons() & Qt.RightButton)
        if right and not self._right_down and self._has_media \
                and self.isVisible() and not self.controls.menu_open \
                and self.video_container.frameGeometry().contains(
                    self.video_container.mapFromGlobal(pos)):
            self._set_chrome_visible(True)
            self.controls.show_context_menu(pos)
        self._right_down = right
        moved = self._last_cursor is not None and pos != self._last_cursor
        self._last_cursor = pos
        if not moved or not self.isVisible():
            return
        if not self.frameGeometry().contains(pos):
            return
        if not self._chrome_visible:
            self._set_chrome_visible(True)
            return
        # Curseur sur la pilule ou le panneau : ne pas masquer sous la main.
        widget = QApplication.widgetAt(pos)
        while widget is not None:
            if widget in (self.controls, self.sidebar):
                self._chrome_timer.stop()
                return
            widget = widget.parentWidget()
        self._arm_chrome_timer()

    def _on_pause_updated(self, paused):
        self._paused = bool(paused)
        self.controls.set_paused(self._paused)
        if self._paused:
            self._chrome_timer.stop()
            self._set_chrome_visible(True)
        elif self._has_media:
            self._cursor_timer.start()
            self._arm_chrome_timer()

    # --- lecture ---------------------------------------------------------
    def _change_volume(self, delta):
        volume = max(0, min(100, self.engine.volume() + delta))
        self._on_volume_changed(volume)
        self.controls.set_volume(volume)

    def _on_volume_changed(self, volume):
        self.engine.set_volume(volume)
        self.storage.set("volume", int(volume), save=False)

    def toggle_play_pause(self):
        if not self._has_media:
            return
        self._on_pause_updated(self.engine.toggle_pause())
        self._save_playback()

    def toggle_fullscreen(self):
        if self.isFullScreen():
            self.exit_fullscreen()
        else:
            self._set_sidebar_visible(False)
            self.showFullScreen()
            QTimer.singleShot(60, lambda: self._set_chrome_visible(True))

    def exit_fullscreen(self):
        if self.isFullScreen():
            self.showNormal()
            self._set_chrome_visible(True)

    def play_index(self, index):
        path = self.sidebar.playlist.path_at(index)
        if path is None:
            return
        self._current_index = index
        self.sidebar.playlist.set_current(index)
        self._play_path(path)

    def play_library_path(self, path):
        index = self.sidebar.playlist.add_paths([path])
        if index >= 0:
            self.play_index(index)
        else:  # déjà dans la playlist : retrouver son index
            for i in range(self.sidebar.playlist.count()):
                if str(self.sidebar.playlist.path_at(i)) == str(path):
                    self.play_index(i)
                    return

    def _play_path(self, path):
        self._save_playback()
        self._current_path = Path(path)
        self._pending_resume = self.storage.resume_position(path)
        self.engine.load(path)
        self._has_media = True  # le panda laisse la place à la vidéo
        self.stack.setCurrentWidget(self.video_container)
        self._on_pause_updated(False)
        self._set_chrome_visible(True)
        self.setWindowTitle(f"{Path(path).name} - Pandia")
        QTimer.singleShot(700, self._log_media_info)

    def play_next(self):
        if self._current_index + 1 < self.sidebar.playlist.count():
            self.play_index(self._current_index + 1)

    def play_previous(self):
        if self._current_index > 0:
            self.play_index(self._current_index - 1)

    def _on_file_loaded(self):
        self._refresh_tracks()
        if self._pending_resume > 0:
            self.engine.seek_absolute(self._pending_resume)
            self._pending_resume = 0.0

    def _refresh_tracks(self):
        try:
            audio, subs, aid, sid = self.engine.get_tracks()
        except Exception:
            return
        self.controls.set_tracks(audio, subs, aid, sid)

    def _log_media_info(self):
        info = self.engine.media_info()
        print(f"[INFO MÉDIA] Résolution: {info['width']}x{info['height']} | "
              f"Vidéo: {info['video_codec']} | Audio: {info['audio_codec']}",
              flush=True)

    def _save_playback(self):
        if self._current_path is not None:
            self.storage.record_playback(self._current_path,
                                         self.engine.position(),
                                         self.engine.duration())
            self.storage.save()

    # --- ouverture / scan ------------------------------------------------
    def _add_and_play(self, paths):
        videos = [p for p in paths if Path(p).suffix.lower() in VIDEO_EXTENSIONS]
        if not videos:
            return
        first_new = self.sidebar.playlist.add_paths(videos)
        if first_new >= 0:
            self.play_index(first_new)

    def open_files_dialog(self):
        from PySide6.QtCore import QStandardPaths
        start = QStandardPaths.writableLocation(QStandardPaths.MoviesLocation)
        paths, _ = QFileDialog.getOpenFileNames(
            self, "Ouvrir des vidéos", start,
            "Fichiers vidéo (*.mkv *.mp4 *.avi *.mov *.webm *.m4v *.ts *.wmv);;"
            "Tous les fichiers (*.*)")
        if paths:
            self._add_and_play(paths)

    def open_folder_dialog(self):
        folder = QFileDialog.getExistingDirectory(self, "Ouvrir un dossier de vidéos")
        if folder:
            self._start_scan([folder], mode="playlist")

    def add_library_folder(self):
        folder = QFileDialog.getExistingDirectory(
            self, "Ajouter un dossier ou un disque à la bibliothèque")
        if not folder:
            return
        folders = list(self.storage.get("library_folders") or [])
        if folder not in folders:
            folders.append(folder)
            self.storage.set("library_folders", folders)
        self._start_scan([folder], mode="library")

    def _start_scan(self, folders, mode):
        self._cancel_scan()
        self._scan_mode = mode
        self._scan_worker = LibraryScanWorker(folders, self)
        self._scan_worker.batch_found.connect(self._on_scan_batch)
        self._scan_worker.progress.connect(
            lambda n: self.sidebar.library.set_scanning(True, n))
        self._scan_worker.scan_finished.connect(self._on_scan_finished)
        if mode == "library":
            self.sidebar.library.set_scanning(True, 0)
            self.sidebar.setCurrentIndex(1)
        self._set_sidebar_visible(True)
        self._scan_worker.start()

    def _cancel_scan(self):
        if self._scan_worker is not None and self._scan_worker.isRunning():
            self._scan_worker.requestInterruption()
            self._scan_worker.wait(500)

    def _on_scan_batch(self, entries):
        if self._scan_mode == "library":
            self.storage.upsert_library_batch(entries)  # O(lot), pas de save ici
            self._library_refresh_timer.start()          # UI groupée, pas par fichier
        else:
            first_new = self.sidebar.playlist.add_paths(
                [e["path"] for e in entries])
            if first_new >= 0 and self._current_index < 0:
                self.play_index(first_new)

    def _on_scan_finished(self, completed):
        self.sidebar.library.set_scanning(False)
        if self._scan_mode == "library":
            self.storage.save()  # une seule sauvegarde, à la fin du scan
            count = len(self.storage.library)
            self.sidebar.library.lbl_status.setText(
                f"Bibliothèque : {count} vidéo(s)"
                + ("." if completed else " (scan arrêté)."))
            self._refresh_library()
        self._scan_worker = None
        self._scan_mode = None

    def _refresh_library(self):
        query = self.sidebar.library.search.text().strip()
        entries = self.storage.library_items(query)
        recents = self.storage.recents() if not query else ()
        self.sidebar.library.set_items(entries, recents)
        if entries and not query:
            self.sidebar.library.lbl_status.setText(
                f"Bibliothèque : {len(entries)} vidéo(s). Double-clic pour lire.")
        self._maybe_thumbnails(entries)

    def _maybe_thumbnails(self, entries):
        if not self.storage.get("thumbnails") or self.storage.modest_active():
            return
        missing = [e["path"] for e in entries[:60]
                   if not thumbnail_path(self.storage.dir, e["path"]).is_file()]
        cached = [e["path"] for e in entries[:60]
                  if thumbnail_path(self.storage.dir, e["path"]).is_file()]
        for path in cached:
            self.sidebar.library.set_thumbnail(
                path, str(thumbnail_path(self.storage.dir, path)))
        if not missing:
            return
        if self._thumb_worker is not None and self._thumb_worker.isRunning():
            self._thumb_worker.requestInterruption()
            self._thumb_worker.wait(300)
        self._thumb_worker = ThumbnailWorker(self.storage.dir, missing, self)
        self._thumb_worker.ready.connect(self.sidebar.library.set_thumbnail)
        self._thumb_worker.start()

    def add_subtitle_dialog(self):
        path, _ = QFileDialog.getOpenFileName(
            self, "Charger des sous-titres", "",
            "Sous-titres (*.srt *.ass *.vtt *.ssa);;Tous les fichiers (*.*)")
        if path:
            if Path(path).suffix.lower() not in SUBTITLE_EXTENSIONS:
                QMessageBox.warning(self, "Sous-titres",
                                    "Format de sous-titres non reconnu.")
                return
            self.engine.add_subtitle_file(path)
            QTimer.singleShot(500, self._refresh_tracks)

    # --- glisser-déposer ---------------------------------------------------
    def dragEnterEvent(self, event):
        if event.mimeData().hasUrls():
            event.acceptProposedAction()

    def dropEvent(self, event):
        files, folders = [], []
        for url in event.mimeData().urls():
            path = Path(url.toLocalFile())
            if path.is_dir():
                folders.append(str(path))
            elif path.is_file():
                if path.suffix.lower() in SUBTITLE_EXTENSIONS:
                    self.engine.add_subtitle_file(path)
                    QTimer.singleShot(500, self._refresh_tracks)
                else:
                    files.append(path)
        if files:
            self._add_and_play(files)
        if folders:
            self._start_scan(folders, mode="playlist")

    def resizeEvent(self, event):
        super().resizeEvent(event)
        if self.controls is not None:
            self._place_controls()

    def moveEvent(self, event):
        super().moveEvent(event)
        if self.controls is not None:
            self._place_controls()

    def changeEvent(self, event):
        super().changeEvent(event)
        if self.controls is None:
            return
        if self.isMinimized():
            self.controls.hide()
        elif self._has_media and self._chrome_visible:
            self._place_controls()
            self.controls.show()

    # --- tray / fermeture --------------------------------------------------
    def _restore_from_tray(self):
        self.showNormal()
        self._set_chrome_visible(True)
        self.animator.fade_window(self)
        self.raise_()
        self.activateWindow()

    def quit_app(self):
        self._quitting = True
        self.close()

    def closeEvent(self, event):
        if (not self._quitting
                and self.storage.get("close_behavior") == "tray"
                and self._tray is not None):
            # Croix = zone de notification : pause, mémoire libérée au max.
            self._save_playback()
            self.engine.pause()
            self._on_pause_updated(True)
            self._tray.show()
            self.controls.hide()
            self.hide()
            event.ignore()
            return
        self._save_playback()
        self.storage.save()
        self._chrome_timer.stop()
        self._cursor_timer.stop()
        self.controls.hide()
        self._cancel_scan()
        if self._thumb_worker is not None and self._thumb_worker.isRunning():
            self._thumb_worker.requestInterruption()
            self._thumb_worker.wait(300)
        if self._tray is not None:
            self._tray.hide()
        self.engine.shutdown()
        super().closeEvent(event)
        app = QApplication.instance()
        if app is not None:
            app.quit()
