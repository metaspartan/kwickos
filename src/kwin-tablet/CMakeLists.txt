cmake_minimum_required(VERSION 3.20)
project(kwick_tablet VERSION 1.0 LANGUAGES CXX)

set(QT_MIN_VERSION "6.6.0")
set(KF_MIN_VERSION "6.0.0")
set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

find_package(ECM ${KF_MIN_VERSION} REQUIRED NO_MODULE)
set(CMAKE_MODULE_PATH ${CMAKE_MODULE_PATH} ${ECM_MODULE_PATH})

include(KDEInstallDirs)
include(KDECMakeSettings)
include(KDECompilerSettings NO_POLICY_SCOPE)

find_package(Qt6 ${QT_MIN_VERSION} CONFIG REQUIRED COMPONENTS Core Gui Quick Widgets DBus)
find_package(KF6 ${KF_MIN_VERSION} REQUIRED COMPONENTS Config CoreAddons WindowSystem)
find_package(KWin REQUIRED)

list(APPEND CMAKE_AUTOMOC_MACRO_NAMES "KWIN_EFFECT_FACTORY_SUPPORTED")

kcoreaddons_add_plugin(kwick_tablet INSTALL_NAMESPACE "kwin/effects/plugins")

target_sources(kwick_tablet PRIVATE
    main.cpp
    tableteffect.cpp
)

qt_add_resources(kwick_tablet "kwick_tablet_resources"
    PREFIX "/effects/kwick_tablet"
    FILES
        shaders/frame.vert
        shaders/frame.frag
        qml/main.qml
        qml/AppCard.qml
)

target_link_libraries(kwick_tablet PRIVATE
    KWin::kwin
    Qt6::Core
    Qt6::Gui
    Qt6::Quick
    Qt6::DBus
    KF6::ConfigCore
    KF6::CoreAddons
    epoxy::epoxy
)
