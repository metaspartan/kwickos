#pragma once

class QWidget;

namespace kp {

class Editor;

QWidget *createLayersPanel(Editor *editor, QWidget *parent);
QWidget *createHistoryPanel(Editor *editor, QWidget *parent);
QWidget *createColorPanel(Editor *editor, QWidget *parent);
QWidget *createNavigatorPanel(Editor *editor, QWidget *parent);
QWidget *createPropertiesPanel(Editor *editor, QWidget *parent);

}
