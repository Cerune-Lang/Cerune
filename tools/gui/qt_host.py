"""Qt Widgets presenter. The Node host checks each frame before delivery."""
import json
import os
import sys
import threading
from PySide6.QtCore import QObject, QPointF, QRectF, Qt, QTimer, Signal
from PySide6.QtGui import QFont, QFontDatabase, QColor, QPainter, QPen, QPolygonF
from PySide6.QtWidgets import (
    QApplication, QCheckBox, QFrame, QHBoxLayout, QLabel, QLineEdit, QPushButton,
    QScrollArea, QSizePolicy, QSlider, QVBoxLayout, QWidget,
)


def application():
    app = QApplication([])
    # The offscreen Qt platform on Windows starts with an empty font database.
    if app.platformName() == "offscreen" and not QFontDatabase.families() and os.name == "nt":
        for name in ("segoeui.ttf", "YuGothM.ttc", "meiryo.ttc"):
            QFontDatabase.addApplicationFont(os.path.join(os.environ["SystemRoot"], "Fonts", name))
        font = QFont()
        font.setFamilies(["Segoe UI", "Yu Gothic", "Meiryo"])
        app.setFont(font)
    return app


def color(n):
    return f"#{n:06x}"


class Surface(QWidget):
    def __init__(self, args, send):
        super().__init__()
        self.target, self.w, self.h, self.arrows = args[1:5]
        self.send = send
        self.ops = []
        self.setAccessibleName(args[8])
        self.setMinimumSize(self.w, self.h)
        self.setSizePolicy(QSizePolicy.Policy.Expanding, QSizePolicy.Policy.Fixed)
        if self.target:
            self.setFocusPolicy(Qt.FocusPolicy.StrongFocus)
        else:
            self.setFixedSize(self.w, self.h)

    def origin(self):
        return (self.width() - self.w) // 2, (self.height() - self.h) // 2

    def mouseReleaseEvent(self, event):
        x, y = self.origin()
        point = event.position()
        if (self.target and event.button() == Qt.MouseButton.LeftButton and
                x <= point.x() < x + self.w and y <= point.y() < y + self.h):
            self.send("pointer", self.target, int(point.x()) - x, int(point.y()) - y)

    def keyPressEvent(self, event):
        keys = [Qt.Key.Key_Left, Qt.Key.Key_Up, Qt.Key.Key_Right, Qt.Key.Key_Down]
        if self.arrows and event.key() in keys:
            self.send("key", self.target, keys.index(event.key()) + 1)
        elif event.key() in [Qt.Key.Key_Return, Qt.Key.Key_Enter, Qt.Key.Key_Space]:
            self.send("pointer", self.target, self.w // 2, self.h // 2)
        else:
            super().keyPressEvent(event)

    def paintEvent(self, _):
        with QPainter(self) as p:
            p.translate(*self.origin())
            p.setClipRect(0, 0, self.w, self.h)
            p.setRenderHint(QPainter.RenderHint.Antialiasing)
            for op, a, b, c, d, e, f, ink, text in self.ops:
                brush = QColor(color(ink))
                p.setPen(Qt.PenStyle.NoPen)
                p.setBrush(brush)
                if op == 21:
                    p.drawRect(a, b, c, d)
                elif op == 22:
                    p.drawEllipse(QPointF(a, b), c, c)
                elif op == 23:
                    p.setPen(QPen(brush, e))
                    p.drawLine(a, b, c, d)
                elif op == 24:
                    p.drawPolygon(QPolygonF([QPointF(a, b), QPointF(c, d), QPointF(e, f)]))
                elif op == 25:
                    font = p.font()
                    font.setPixelSize(c)
                    p.setFont(font)
                    p.setPen(brush)
                    p.drawText(a, b, text)
                elif op == 26:
                    p.drawRoundedRect(QRectF(a, b, c, d), e, e)
                elif op == 27:
                    p.setOpacity(a / 100)
            if self.hasFocus():
                p.setOpacity(1)
                p.setBrush(Qt.BrushStyle.NoBrush)
                p.setPen(self.palette().highlight().color())
                p.drawRect(0, 0, self.w - 1, self.h - 1)


class Action(QPushButton):
    def minimumSizeHint(self):
        return self.layout().minimumSize()

    def sizeHint(self):
        return self.layout().sizeHint()

    def keyPressEvent(self, event):
        if event.key() in [Qt.Key.Key_Return, Qt.Key.Key_Enter]:
            self.click()
        else:
            super().keyPressEvent(event)


class View(QScrollArea):
    def __init__(self, emit, style=""):
        super().__init__()
        self.emit = emit
        self.style_text = style
        self.theme = None
        self.busy = True
        self.frame = 0
        self.targets = {}
        self.pending_resize = False
        self.setWidgetResizable(True)
        self.setFrameShape(QScrollArea.Shape.NoFrame)
        self.timer = QTimer(self)
        self.timer.setSingleShot(True)
        self.timer.timeout.connect(self.animate)
        self.window_size = None
        self.resize_timer = QTimer(self)
        self.resize_timer.setSingleShot(True)
        self.resize_timer.timeout.connect(self.resized)

    def closeEvent(self, event):
        self.timer.stop()
        self.busy = True
        self.emit({"kind": "close"})
        super().closeEvent(event)

    def resizeEvent(self, event):
        super().resizeEvent(event)
        size = (self.width(), self.height())
        if self.frame and self.window_size is not None and size != self.window_size:
            self.resize_timer.start(100)
        self.window_size = size

    def animate(self):
        if any((isinstance(w, QSlider) and w.isSliderDown()) or
               (isinstance(w, (QPushButton, QCheckBox)) and w.isDown())
               for w in self.targets.values()):
            self.timer.start(32)
        else:
            self.send("tick", self.tick)

    def resized(self):
        self.pending_resize = True
        if not self.busy:
            self.pending_resize = False
            self.send("resize", 0, self.width(), self.height())

    def send(self, kind, target, x=0, y=0, text=""):
        if self.busy:
            return
        self.busy = True
        self.timer.stop()
        self.emit(dict(frame=self.frame, kind=kind, target=target, x=x, y=y, text=text))

    def submit(self, key, field):
        value = field.text()
        if len(value.encode()) <= 4096 and not any(c in value for c in "\r\n\0"):
            self.send("submit", key, text=value)

    def draw(self, payload):
        self.timer.stop()
        self.busy = True
        self.frame = payload["index"]
        commands = payload["frame"]
        _, paper, ink, accent, *_, title = commands[0]
        self.setWindowTitle(title)
        if self.theme != (paper, ink, accent):
            self.theme = (paper, ink, accent)
            custom = (self.style_text.replace("@paper", color(paper))
                      .replace("@ink", color(ink)).replace("@accent", color(accent)))
            self.setStyleSheet(
                f"QScrollArea, QWidget#scene {{background:{color(paper)}}}"
                f"QWidget {{color:{color(ink)};font-size:15px}}"
                "QLabel {background:transparent} QPushButton, QLineEdit {padding:6px;"
                f"background:{color(paper)};border:1px solid {color(accent)};border-radius:8px}}"
                f"QPushButton:checked, :focus {{border:2px solid {color(accent)}}}"
                + custom
            )
        focus = next((i for i, w in self.targets.items() if w.hasFocus()), None)
        fields = {i: w.text() for i, w in self.targets.items() if isinstance(w, QLineEdit)}
        scroll = self.verticalScrollBar().value()
        self.targets = {}
        root = QWidget()
        root.setObjectName("scene")
        layouts = [QVBoxLayout(root)]
        canvas = None
        action = None
        delay = None
        for args in commands[1:-1]:
            op, a, b, c, d, e, f, _, text = args
            if op == 11:
                if canvas is not None:
                    canvas = None
                else:
                    if action is not None and layouts[-1] is action.layout():
                        action = None
                    layouts.pop()
                continue
            if canvas is not None:
                canvas.ops.append(args)
                continue
            if op == 18:
                self.tick, delay = a, b
                continue
            if op == 10:
                container = QFrame()
                container.setObjectName(text)
                if action is not None:
                    container.setAttribute(Qt.WidgetAttribute.WA_TransparentForMouseEvents)
                group = QHBoxLayout(container) if a else QVBoxLayout(container)
                group.setContentsMargins(0, 0, 0, 0)
                if not a:
                    group.setAlignment(Qt.AlignmentFlag.AlignTop)
                layouts[-1].addWidget(container)
                layouts.append(group)
                continue
            if op in (12, 13):
                value = text if op == 12 else str(a)
                widget = QLabel()
                widget.setTextFormat(Qt.TextFormat.PlainText)
                widget.setText(value)
                widget.setWordWrap(len(value) > 36)
                if action is not None:
                    action.setAccessibleName((action.accessibleName() + " " + value).strip())
            elif op == 14:
                widget = Action()
                QVBoxLayout(widget).setContentsMargins(10, 7, 10, 7)
                widget.setCheckable(b != 2)
                widget.setChecked(b == 1)
                widget.clicked.connect(lambda checked, key=a: self.send("activate", key))
            elif op == 15:
                widget = QLineEdit(fields.get(a, ""))
                widget.setPlaceholderText(text)
                widget.setAccessibleName(text)
                widget.returnPressed.connect(lambda key=a, w=widget: self.submit(key, w))
            elif op == 16:
                widget = QCheckBox(text.replace("&", "&&"))
                widget.setChecked(bool(b))
                widget.clicked.connect(lambda checked, key=a: self.send("change", key, int(checked)))
            elif op == 17:
                caption = QLabel()
                caption.setTextFormat(Qt.TextFormat.PlainText)
                caption.setText(text)
                layouts[-1].addWidget(caption)
                widget = QSlider(Qt.Orientation.Horizontal)
                widget.setRange(0, c)
                widget.setTracking(False)
                widget.setValue(b)
                widget.setAccessibleName(text)
                widget.valueChanged.connect(lambda value, key=a: self.send("change", key, value))
            elif op == 20:
                widget = canvas = Surface(args, self.send)
            if action is not None:
                widget.setAttribute(Qt.WidgetAttribute.WA_TransparentForMouseEvents)
            layouts[-1].addWidget(widget)
            if op == 14:
                action = widget
                layouts.append(widget.layout())
            if op in (14, 15, 16, 17, 20) and a:
                widget.setObjectName("control-" + str(a))
                self.targets[a] = widget
        layouts[0].addStretch()
        root.setMinimumSize(layouts[0].minimumSize())
        self.setWidget(root)
        if focus in self.targets:
            self.targets[focus].setFocus()
        self.verticalScrollBar().setValue(scroll)
        self.busy = False
        if self.pending_resize:
            self.resized()
        elif delay:
            self.timer.start(delay)


class Pipe(QObject):
    frame = Signal(dict)
    end = Signal()

    def read(self):
        try:
            with os.fdopen(os.dup(0), "rb") as stream:
                for line in stream:
                    self.frame.emit(json.loads(line))
        finally:
            self.end.emit()


if __name__ == "__main__":
    app = application()
    sys.excepthook = lambda *args: (sys.__excepthook__(*args), app.exit(1))
    theme = ""
    if len(sys.argv) == 4:
        with open(sys.argv[3], encoding="utf8") as stream:
            theme = stream.read()
    view = View(lambda event: print(json.dumps(event), flush=True), theme)
    view.resize(int(sys.argv[1]), int(sys.argv[2]))
    view.show()
    pipe = Pipe()
    pipe.frame.connect(view.draw)
    pipe.end.connect(app.quit)
    threading.Thread(target=pipe.read, daemon=True).start()
    sys.exit(app.exec())
