"""Point d'entrée de Pandia."""

import locale
import sys

from PySide6.QtGui import QIcon
from PySide6.QtWidgets import QApplication, QMessageBox

from src.engine import _assets_dir
from src.ui.main_window import MainWindow


def main():
    # libmpv exige le point comme séparateur décimal.
    locale.setlocale(locale.LC_NUMERIC, "C")

    app = QApplication(sys.argv)
    app.setApplicationName("Pandia")
    icon = _assets_dir() / "panda_logo.png"
    if icon.is_file():
        app.setWindowIcon(QIcon(str(icon)))
    try:
        window = MainWindow()  # applique le thème sauvegardé (Dark/Light/Auto)
    except RuntimeError as exc:
        QMessageBox.critical(None, "Pandia", str(exc))
        return 1
    window.show()
    window.animator.fade_window(window)
    return app.exec()


if __name__ == "__main__":
    sys.exit(main())
