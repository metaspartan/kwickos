cmake_minimum_required(VERSION 3.20)
project(kwick-quicklook VERSION 1.0 LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
if(NOT CMAKE_BUILD_TYPE)
    set(CMAKE_BUILD_TYPE Release)
endif()

find_package(Qt6 6.6 REQUIRED COMPONENTS Core Gui DBus Qml Quick Quick3D Svg Widgets)
find_package(KF6Config 6.0 REQUIRED)
find_package(KF6CoreAddons 6.0 REQUIRED)
find_package(KF6KIO 6.0 REQUIRED)
find_package(PkgConfig REQUIRED)
pkg_check_modules(Poppler REQUIRED IMPORTED_TARGET poppler-qt6)
pkg_check_modules(Archive REQUIRED IMPORTED_TARGET libarchive)
pkg_check_modules(Raw REQUIRED IMPORTED_TARGET libraw_r)
pkg_check_modules(Exiv2 REQUIRED IMPORTED_TARGET exiv2)
include(GNUInstallDirs)

set(KWICK_QL_QMLDIR ${CMAKE_INSTALL_FULL_LIBDIR}/kwick-quicklook/qml)

qt_standard_project_setup(REQUIRES 6.6)
qt_policy(SET QTP0001 NEW)

add_library(kwickmesh STATIC mesh.cpp mesh.h)
set_target_properties(kwickmesh PROPERTIES POSITION_INDEPENDENT_CODE ON AUTOMOC OFF)
target_compile_definitions(kwickmesh PRIVATE QT_NO_KEYWORDS)
target_link_libraries(kwickmesh PUBLIC Qt6::Core Qt6::Gui PkgConfig::Archive)

qt_add_executable(kwick-quicklook
    main.cpp
    quicklook.cpp quicklook.h
    previews.cpp previews.h
)

qt_add_qml_module(kwick-quicklook
    URI KwickQuickLook
    VERSION 1.0
    QML_FILES
        qml/Main.qml
        qml/ToolGlyph.qml
        qml/ImagePreview.qml
        qml/PdfPreview.qml
        qml/TextPreview.qml
        qml/MediaPreview.qml
        qml/ListPreview.qml
        qml/FontPreview.qml
        qml/InfoPreview.qml
        qml/ModelPreview.qml
    RESOURCES
        icons/open.svg icons/share.svg icons/reveal.svg icons/expand.svg icons/play.svg icons/pause.svg
        icons/prev.svg icons/next.svg icons/close.svg icons/nearby.svg icons/info.svg icons/wireframe.svg
        icons/solid.svg icons/reset.svg
)

target_compile_definitions(kwick-quicklook PRIVATE QT_NO_KEYWORDS KWICK_QL_QMLDIR="${KWICK_QL_QMLDIR}")
target_link_libraries(kwick-quicklook PRIVATE
    Qt6::Core Qt6::Gui Qt6::DBus Qt6::Qml Qt6::Quick Qt6::Svg
    KF6::ConfigCore KF6::KIOGui KF6::KIOCore
    PkgConfig::Poppler PkgConfig::Archive PkgConfig::Raw PkgConfig::Exiv2 kwickmesh)
target_link_options(kwick-quicklook PRIVATE -Wl,--as-needed -Wl,-O1)

qt_add_library(kwickquicklookmodel MODULE)
qt_add_qml_module(kwickquicklookmodel
    URI KwickQuickLook.Model
    VERSION 1.0
    PLUGIN_TARGET kwickquicklookmodel
    OUTPUT_DIRECTORY ${CMAKE_CURRENT_BINARY_DIR}/qml/KwickQuickLook/Model
    SOURCES model/modelscene.cpp model/modelscene.h
)
target_compile_definitions(kwickquicklookmodel PRIVATE QT_NO_KEYWORDS)
target_include_directories(kwickquicklookmodel PRIVATE ${CMAKE_CURRENT_SOURCE_DIR}/model)
target_link_libraries(kwickquicklookmodel PRIVATE Qt6::Core Qt6::Gui Qt6::Qml Qt6::Quick Qt6::Quick3D kwickmesh)
target_link_options(kwickquicklookmodel PRIVATE -Wl,--as-needed -Wl,-O1)

add_library(kwickmodelthumbnail MODULE thumbnail/modelthumbnail.cpp)
target_link_libraries(kwickmodelthumbnail PRIVATE kwickmesh KF6::KIOGui KF6::CoreAddons)
target_compile_definitions(kwickmodelthumbnail PRIVATE QT_NO_KEYWORDS)
set_target_properties(kwickmodelthumbnail PROPERTIES PREFIX "")

add_executable(kwick-model-thumbnailer thumbnail/main.cpp)
target_link_libraries(kwick-model-thumbnailer PRIVATE kwickmesh Qt6::Core Qt6::Gui)
target_link_options(kwick-model-thumbnailer PRIVATE -Wl,--as-needed -Wl,-O1)

add_library(kwick_quicklook_dolphin MODULE dolphinhook.cpp)
target_link_libraries(kwick_quicklook_dolphin PRIVATE Qt6::Widgets Qt6::DBus KF6::KIOCore KF6::KIOWidgets KF6::KIOFileWidgets KF6::CoreAddons)
target_compile_definitions(kwick_quicklook_dolphin PRIVATE QT_NO_KEYWORDS)
set_target_properties(kwick_quicklook_dolphin PROPERTIES PREFIX "")

install(TARGETS kwick-quicklook kwick-model-thumbnailer RUNTIME DESTINATION ${CMAKE_INSTALL_BINDIR})
install(TARGETS kwickquicklookmodel LIBRARY DESTINATION ${KWICK_QL_QMLDIR}/KwickQuickLook/Model)
install(FILES ${CMAKE_CURRENT_BINARY_DIR}/qml/KwickQuickLook/Model/qmldir DESTINATION ${KWICK_QL_QMLDIR}/KwickQuickLook/Model)
install(TARGETS kwickmodelthumbnail DESTINATION ${CMAKE_INSTALL_LIBDIR}/qt6/plugins/kf6/thumbcreator)
install(TARGETS kwick_quicklook_dolphin DESTINATION ${CMAKE_INSTALL_LIBDIR}/qt6/plugins/kf6/overlayicon)
install(FILES kwick-quicklook.desktop DESTINATION ${CMAKE_INSTALL_DATADIR}/applications)
install(FILES servicemenu/kwick-quicklook.desktop DESTINATION ${CMAKE_INSTALL_DATADIR}/kio/servicemenus)
install(FILES dbus/org.kwickos.QuickLook.service dbus/org.gnome.NautilusPreviewer.service DESTINATION ${CMAKE_INSTALL_DATADIR}/dbus-1/services)
install(FILES kwick-quicklook.svg DESTINATION ${CMAKE_INSTALL_DATADIR}/icons/hicolor/scalable/apps)
install(FILES kwick-model.thumbnailer DESTINATION ${CMAKE_INSTALL_DATADIR}/thumbnailers)
install(FILES kwick-models.xml DESTINATION ${CMAKE_INSTALL_DATADIR}/mime/packages)
