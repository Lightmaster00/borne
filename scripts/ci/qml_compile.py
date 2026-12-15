#!/usr/bin/env python3
"""Compiles every QML file of the interface with Qt's own engine, without a window.

qmllint (scripts/check-qml.sh) reads each file but does not build it: a component that cannot load
— a handler or a property set twice on one object, for one — passes it, and the interface then
refuses to start. Here each file is compiled as the engine would load it; any such error fails.

    python3 scripts/ci/qml_compile.py <repo> [<qml import dir>]

Needs PySide6 (with shiboken6) importable; CI passes Qt's merged qml folder (qt/qml) so that
add-on modules (QtQuick.Pdf…) resolve as in the packaged app.
"""
import pathlib
import sys

from PySide6.QtCore import QUrl
from PySide6.QtGui import QGuiApplication
from PySide6.QtQml import QQmlComponent, QQmlEngine


def main() -> int:
    root = pathlib.Path(sys.argv[1]).resolve()
    app = QGuiApplication(sys.argv[:1])  # noqa: F841 — the engine needs an application
    engine = QQmlEngine()
    engine.addImportPath(str(root / "ui" / "imports"))
    if len(sys.argv) > 2:
        engine.addImportPath(str(pathlib.Path(sys.argv[2]).resolve()))
    failed = 0
    files = sorted(f for f in (root / "ui").rglob("*.qml") if "launcher" not in f.parts)
    for f in files:
        component = QQmlComponent(engine, QUrl.fromLocalFile(str(f)), QQmlComponent.PreferSynchronous)
        if component.isError():
            failed += 1
            print(f"✗ {f.relative_to(root)}")
            for e in component.errors()[:3]:
                print(f"    {e.toString()}")
    if failed:
        print(f"QML: {failed} of {len(files)} files would not load")
        return 1
    print(f"QML: the {len(files)} files compile with the engine")
    return 0


if __name__ == "__main__":
    sys.exit(main())
