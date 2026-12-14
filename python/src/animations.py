"""Animations smooth façon Apple : courtes, douces, interruptibles.

Module unique. Règles de légèreté : 130-190 ms, OutCubic, opacité et
position uniquement, effet d'opacité retiré après chaque transition,
jamais d'effet graphique sur le widget vidéo natif libmpv.
Désactivées si l'utilisateur les coupe, en mode machine modeste, ou
si Windows réduit les animations.
"""

import sys

from PySide6.QtCore import QEasingCurve, QPropertyAnimation
from PySide6.QtWidgets import QGraphicsOpacityEffect

DURATION_MS = 170        # panneau / fenêtre
DURATION_FAST_MS = 130   # listes déroulantes, onglets, contrôleur


def windows_animations_enabled() -> bool:
    """False si Windows demande de réduire les animations (repli : True)."""
    if not sys.platform.startswith("win"):
        return True
    try:
        import ctypes
        SPI_GETCLIENTAREAANIMATION = 0x1042
        enabled = ctypes.c_int(1)
        ok = ctypes.windll.user32.SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION, 0, ctypes.byref(enabled), 0)
        return bool(enabled.value) if ok else True
    except Exception:
        return True


class AnimationController:
    """Point unique pour toutes les animations de l'interface."""

    def __init__(self, enabled=True):
        self.enabled = enabled
        self._running = {}  # widget -> animation (interruptible)

    def configure(self, user_enabled, modest):
        self.enabled = bool(user_enabled) and not modest \
            and windows_animations_enabled()

    @property
    def duration(self):
        return DURATION_MS

    def _fade_widget(self, widget, duration):
        effect = QGraphicsOpacityEffect(widget)
        widget.setGraphicsEffect(effect)
        anim = QPropertyAnimation(effect, b"opacity", widget)
        anim.setDuration(duration)
        anim.setEasingCurve(QEasingCurve.OutCubic)
        anim.setStartValue(0.0)
        anim.setEndValue(1.0)
        anim.finished.connect(lambda: widget.setGraphicsEffect(None))
        anim.start(QPropertyAnimation.DeleteWhenStopped)
        return anim

    def fade(self, widget, show=True, on_finished=None, fast=False):
        """Fondu entrant/sortant d'un panneau ou du contrôleur."""
        previous = self._running.pop(widget, None)
        if previous is not None:
            previous.stop()  # interruptible : la nouvelle intention gagne
        if not self.enabled:
            widget.setVisible(show)
            widget.setGraphicsEffect(None)
            if on_finished:
                on_finished()
            return
        effect = widget.graphicsEffect()
        if not isinstance(effect, QGraphicsOpacityEffect):
            effect = QGraphicsOpacityEffect(widget)
            widget.setGraphicsEffect(effect)
        if show:
            widget.setVisible(True)
        anim = QPropertyAnimation(effect, b"opacity", widget)
        anim.setDuration(DURATION_FAST_MS if fast else DURATION_MS)
        anim.setEasingCurve(QEasingCurve.OutCubic)
        anim.setStartValue(0.0 if show else effect.opacity())
        anim.setEndValue(1.0 if show else 0.0)
        self._running[widget] = anim

        def finish():
            self._running.pop(widget, None)
            if not show:
                widget.setVisible(False)
            widget.setGraphicsEffect(None)  # aucun effet permanent = perf
            if on_finished:
                on_finished()

        anim.finished.connect(finish)
        anim.start()

    def fade_window(self, window):
        """Fondu bref de la fenêtre (ouverture, restauration du tray)."""
        if not self.enabled:
            window.setWindowOpacity(1.0)
            return
        window.setWindowOpacity(0.0)
        anim = QPropertyAnimation(window, b"windowOpacity", window)
        anim.setDuration(190)
        anim.setEasingCurve(QEasingCurve.OutCubic)
        anim.setStartValue(0.0)
        anim.setEndValue(1.0)
        anim.finished.connect(lambda: window.setWindowOpacity(1.0))
        self._window_anim = anim
        anim.start()

    def fade_tab(self, widget):
        """Fondu bref au changement d'onglet du panneau latéral."""
        if self.enabled and widget is not None:
            self._fade_widget(widget, DURATION_FAST_MS)
