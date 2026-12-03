cmake_minimum_required(VERSION 3.20)
project(kwick-capture VERSION 1.0 LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
if(NOT CMAKE_BUILD_TYPE)
    set(CMAKE_BUILD_TYPE Release)
endif()
option(KWICK_CAPTURE_TESTS "Build the capture unit tests" OFF)
option(KWICK_CAPTURE_CORE_ONLY "Build only the upload and history core" OFF)

find_package(Qt6 6.6 REQUIRED COMPONENTS Core Gui Network)
find_package(Qt6Keychain REQUIRED)
find_package(CURL REQUIRED)
include(GNUInstallDirs)

qt_standard_project_setup(REQUIRES 6.6)

add_library(capturecore STATIC
    naming.cpp naming.h
    sigv4.cpp sigv4.h
    sxcu.cpp sxcu.h
    history.cpp history.h
    keyring.cpp keyring.h
    destinations.cpp destinations.h
    transfer.cpp transfer.h
    uploads.cpp uploads.h
)
target_compile_definitions(capturecore PUBLIC QT_NO_KEYWORDS)
target_link_libraries(capturecore PUBLIC Qt6::Core Qt6::Gui Qt6::Network Qt6Keychain::Qt6Keychain CURL::libcurl)

if(KWICK_CAPTURE_TESTS)
    find_package(Qt6 6.6 REQUIRED COMPONENTS Test)
    enable_testing()
    qt_add_executable(capture-tests tests/test_core.cpp tests/test_core.h)
    target_link_libraries(capture-tests PRIVATE capturecore Qt6::Test)
    target_compile_definitions(capture-tests PRIVATE CAPTURE_FIXTURES="${CMAKE_CURRENT_SOURCE_DIR}/tests/fixtures")
    add_test(NAME capture-tests COMMAND capture-tests)
    qt_add_executable(capture-integration tests/test_integration.cpp tests/test_integration.h)
    target_link_libraries(capture-integration PRIVATE capturecore Qt6::Test)
endif()

if(KWICK_CAPTURE_CORE_ONLY)
    return()
endif()

find_package(Qt6 6.6 REQUIRED COMPONENTS DBus Qml Quick Svg Widgets)
find_package(KF6Config 6.0 REQUIRED)
find_package(KF6DBusAddons 6.0 REQUIRED)
find_package(KF6StatusNotifierItem 6.0 REQUIRED)
find_package(LayerShellQt REQUIRED)
qt_policy(SET QTP0001 NEW)

qt_add_executable(kwick-capture
    main.cpp
    app.cpp app.h
    store.cpp store.h
    tray.cpp tray.h
    grabber.cpp grabber.h
    portal.cpp portal.h
    recorder.cpp recorder.h
    canvas.cpp canvas.h
    images.cpp images.h
)

set(CAPTURE_ICONS
    icons/close.svg icons/screen.svg icons/window.svg icons/selection.svg
    icons/rec-screen.svg icons/rec-selection.svg icons/text.svg icons/color.svg
    icons/chevron.svg icons/check.svg icons/pen.svg icons/highlighter.svg
    icons/line.svg icons/arrow.svg icons/rect.svg icons/ellipse.svg
    icons/type.svg icons/redact.svg icons/crop.svg icons/undo.svg
    icons/redo.svg icons/share.svg icons/copy.svg icons/save.svg
    icons/stop.svg icons/timer.svg icons/mic.svg icons/pointer.svg
    icons/folder.svg icons/markup.svg icons/select.svg
    icons/upload.svg icons/link.svg icons/pin.svg icons/trash.svg
    icons/history.svg icons/search.svg icons/gear.svg icons/photo.svg
    icons/terminal.svg icons/plus.svg icons/keyboard.svg icons/cloud.svg
    icons/play.svg icons/clock.svg icons/bolt.svg icons/more.svg
    kwick-capture.svg
)

qt_add_qml_module(kwick-capture
    URI KwickCapture
    VERSION 1.0
    QML_FILES
        qml/Palette.qml
        qml/Glyph.qml
        qml/ToolButton.qml
        qml/PanelBox.qml
        qml/MenuRow.qml
        qml/Bar.qml
        qml/Overlay.qml
        qml/Thumb.qml
        qml/Toast.qml
        qml/Pill.qml
        qml/ColorPanel.qml
        qml/Markup.qml
        qml/Look.qml
        qml/Btn.qml
        qml/Field.qml
        qml/Switch.qml
        qml/Choice.qml
        qml/Popup.qml
        qml/SettingRow.qml
        qml/Section.qml
        qml/History.qml
        qml/Settings.qml
        qml/DestinationSheet.qml
        qml/WorkflowSheet.qml
        qml/KeyRecorder.qml
        qml/Pin.qml
    RESOURCES ${CAPTURE_ICONS}
)

target_link_libraries(kwick-capture PRIVATE
    capturecore
    Qt6::Core Qt6::Gui Qt6::DBus Qt6::Network Qt6::Qml Qt6::Quick Qt6::Svg Qt6::Widgets
    KF6::ConfigCore KF6::DBusAddons KF6::StatusNotifierItem LayerShellQt::Interface)
target_link_options(kwick-capture PRIVATE -Wl,--as-needed -Wl,-O1)

install(TARGETS kwick-capture RUNTIME DESTINATION ${CMAKE_INSTALL_BINDIR})
install(FILES kwick-capture.desktop kwick-capture-history.desktop DESTINATION ${CMAKE_INSTALL_DATADIR}/applications)
install(FILES kwick-capture.svg DESTINATION ${CMAKE_INSTALL_DATADIR}/icons/hicolor/scalable/apps)
