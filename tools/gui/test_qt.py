"""Offscreen Qt interaction. Only the test widget can be rendered to a PNG."""
import json
import os
import sys
from pathlib import Path

os.environ["QT_QPA_PLATFORM"] = "offscreen"
from PySide6.QtCore import Qt
from PySide6.QtTest import QTest
from PySide6.QtGui import QFontDatabase
from qt_host import View, application


app = application()
assert QFontDatabase.families()
assert app.platformName() == "offscreen"
events = []
view = View(events.append, "QWidget#orbit QLabel {color:@accent}")
view.resize(480, 500)
view.show()
app.processEvents()
frame = json.load(sys.stdin.buffer)


def show():
    view.draw(dict(index=len(events) + 1, frame=frame))
    app.processEvents()


show()
assert view.targets[2].parentWidget().objectName() == "orbit"
assert view.horizontalScrollBar().maximum() == 0
if os.environ.get("GUI_PREVIEW") == "1":
    output = Path("target/gui-preview")
    output.mkdir(parents=True, exist_ok=True)
    assert view.grab().save(str(output / "orbit-qt.png"))
QTest.keyClick(view.targets[1], Qt.Key.Key_Left)
assert events[-1]["kind"] == "key" and events[-1]["x"] == 1
show()
QTest.keyClick(view.targets[2], Qt.Key.Key_Space)
assert events[-1]["kind"] == "change" and events[-1]["x"] == 0
show()
QTest.keyClick(view.targets[3], Qt.Key.Key_Right)
assert events[-1]["kind"] == "change" and events[-1]["x"] == 205
show()
QTest.mouseClick(view.targets[4], Qt.MouseButton.LeftButton)
assert events[-1]["kind"] == "activate" and events[-1]["target"] == 4
show()
QTest.mouseClick(view.targets[1], Qt.MouseButton.LeftButton)
assert events[-1]["kind"] == "pointer"
view.close()
assert events[-1]["kind"] == "close"
assert len(events) == 6
