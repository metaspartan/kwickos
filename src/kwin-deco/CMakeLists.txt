cmake_minimum_required(VERSION 3.20)
project(kwick_deco VERSION 1.0 LANGUAGES CXX)

set(QT_MIN_VERSION "6.6.0")
set(KF_MIN_VERSION "6.0.0")
set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

find_package(ECM ${KF_MIN_VERSION} REQUIRED NO_MODULE)
set(CMAKE_MODULE_PATH ${CMAKE_MODULE_PATH} ${ECM_MODULE_PATH})

include(KDEInstallDirs)
include(KDECMakeSettings)
include(KDECompilerSettings NO_POLICY_SCOPE)

find_package(Qt6 ${QT_MIN_VERSION} CONFIG REQUIRED COMPONENTS Core Gui)
find_package(KF6Config ${KF_MIN_VERSION} REQUIRED)
find_package(KF6CoreAddons ${KF_MIN_VERSION} REQUIRED)
find_package(KDecoration3 REQUIRED)

kcoreaddons_add_plugin(org.kwickos.deco INSTALL_NAMESPACE "org.kde.kdecoration3")

target_sources(org.kwickos.deco PRIVATE
    kwickdeco.cpp
)

target_link_libraries(org.kwickos.deco PRIVATE
    KDecoration3::KDecoration
    Qt6::Core
    Qt6::Gui
    KF6::ConfigCore
    KF6::CoreAddons
)
