"""Thèmes Dark / Light façon Liquid Glass léger.

Semi-transparence simple et bords arrondis uniquement : aucun flou
temps réel sur la vidéo, donc coût quasi nul même en 4K.
"""

_COMMON = """
QPushButton { border-radius: 9px; padding: 6px 12px; font-weight: 500; }
QComboBox, QLineEdit { border-radius: 9px; padding: 4px 8px; }
QCheckBox { spacing: 8px; }
QSlider::groove:horizontal { border: none; height: 6px; border-radius: 3px; }
QSlider::sub-page:horizontal { border-radius: 3px; }
QSlider::handle:horizontal { width: 14px; height: 14px; margin: -4px 0; border-radius: 7px; }
QListWidget { border: none; border-radius: 12px; padding: 4px; }
QListWidget::item { border-radius: 8px; padding: 6px 8px; }
QTabWidget::pane { border: none; }
QTabBar::tab { border-radius: 9px; padding: 6px 14px; margin: 2px; }
QPushButton#playButton { font-size: 20px; padding: 4px 14px; }
QPushButton#iconButton { background: transparent; border: none;
    font-size: 17px; padding: 5px 9px; }
QWidget#controlBar { border-radius: 24px; background: transparent; }
QWidget#controlBar QPushButton { background: transparent; border: none; color: #ffffff; }
QWidget#controlBar QPushButton:hover { background: rgba(255, 255, 255, 34); }
QWidget#controlBar QPushButton#playButton { background: rgba(255, 255, 255, 38);
    border-radius: 14px; padding: 6px 12px; }
QWidget#controlBar QPushButton::menu-indicator { image: none; width: 0; }
QWidget#controlBar QLabel { color: rgba(255, 255, 255, 205); }
QWidget#controlBar QSlider::groove:horizontal { background: rgba(255, 255, 255, 72); height: 5px; }
QWidget#controlBar QSlider::sub-page:horizontal { background: #ff6b5e; }
QWidget#controlBar QSlider::handle:horizontal { background: #ffffff; width: 13px; height: 13px; margin: -4px 0; border-radius: 7px; }
QWidget#controlBar QLabel { background: transparent; }
QPushButton#homeButton { border-radius: 12px; padding: 10px 22px; font-size: 14px; }
QLabel#homeTitle { font-size: 40px; font-weight: 700; }
QLabel#homeSubtitle { font-size: 15px; }
QMenu { border-radius: 12px; padding: 6px; }
QMenu::item { border-radius: 8px; padding: 6px 24px 6px 12px; }
"""

DARK_THEME = _COMMON + """
QMainWindow, QWidget { background-color: #121214; color: #e4e4e7;
    font-family: 'Segoe UI', sans-serif; font-size: 13px; }
QTabWidget#sidebar { background-color: rgba(28, 28, 32, 235);
    border-radius: 16px; }
QPushButton { background-color: rgba(58, 58, 64, 200);
    border: 1px solid rgba(255, 255, 255, 28); color: #f4f4f5; }
QPushButton:hover { background-color: rgba(82, 82, 91, 220); }
QComboBox, QLineEdit { background-color: rgba(39, 39, 42, 220);
    border: 1px solid rgba(255, 255, 255, 28); color: #f4f4f5; }
QSlider::groove:horizontal { background: #27272a; }
QSlider::sub-page:horizontal { background: #0a84ff; }
QSlider::handle:horizontal { background: #ffffff; }
QLabel#timeLabel { color: #a1a1aa; }
QListWidget { background-color: rgba(24, 24, 27, 200); }
QListWidget::item:selected { background-color: rgba(82, 82, 91, 200); }
QTabBar::tab { background-color: transparent; color: #a1a1aa; }
QTabBar::tab:selected { background-color: rgba(82, 82, 91, 220); color: #ffffff; }
QWidget#homeScreen { background-color: #121214; }
QLabel#homeSubtitle { color: #a1a1aa; }
QMenu { background-color: rgba(36, 36, 40, 245); color: #f4f4f5;
    border: 1px solid rgba(255, 255, 255, 28); }
QMenu::item:selected { background-color: rgba(82, 82, 91, 220); }
"""

LIGHT_THEME = _COMMON + """
QMainWindow, QWidget { background-color: #f5f5f7; color: #1d1d1f;
    font-family: 'Segoe UI', sans-serif; font-size: 13px; }
QTabWidget#sidebar { background-color: rgba(255, 255, 255, 235);
    border-radius: 16px; }
QPushButton { background-color: rgba(255, 255, 255, 210);
    border: 1px solid rgba(0, 0, 0, 22); color: #1d1d1f; }
QPushButton:hover { background-color: rgba(232, 232, 237, 230); }
QComboBox, QLineEdit { background-color: rgba(255, 255, 255, 220);
    border: 1px solid rgba(0, 0, 0, 22); color: #1d1d1f; }
QSlider::groove:horizontal { background: #d2d2d7; }
QSlider::sub-page:horizontal { background: #0071e3; }
QSlider::handle:horizontal { background: #ffffff; border: 1px solid #d2d2d7; }
QLabel#timeLabel { color: #6e6e73; }
QListWidget { background-color: rgba(255, 255, 255, 200); }
QListWidget::item:selected { background-color: rgba(220, 220, 228, 220); }
QTabBar::tab { background-color: transparent; color: #6e6e73; }
QTabBar::tab:selected { background-color: rgba(255, 255, 255, 240); color: #1d1d1f; }
QWidget#homeScreen { background-color: #f5f5f7; }
QLabel#homeSubtitle { color: #6e6e73; }
QMenu { background-color: rgba(255, 255, 255, 245); color: #1d1d1f;
    border: 1px solid rgba(0, 0, 0, 22); }
QMenu::item:selected { background-color: rgba(220, 220, 228, 220); }
"""


def theme_stylesheet(effective_theme: str) -> str:
    return LIGHT_THEME if effective_theme == "light" else DARK_THEME
