cmake_minimum_required(VERSION 3.20)
project(kwick-settings VERSION 1.0 LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_AUTOMOC ON)

find_package(Qt6 6.6.0 CONFIG REQUIRED COMPONENTS Core Gui Widgets Network Qml Quick QuickControls2)
find_package(KF6WindowSystem 6.0.0 REQUIRED)
find_package(KF6KCMUtils 6.0.0 QUIET)

add_executable(kwick-settings-app main.cpp platform.cpp platform.h worker.cpp worker.h texttools.cpp texttools.h highlighter.cpp highlighter.h)
target_link_libraries(kwick-settings-app PRIVATE Qt6::Widgets Qt6::Network Qt6::Qml Qt6::Quick Qt6::QuickControls2 KF6::WindowSystem)
if(KF6KCMUtils_FOUND)
    target_link_libraries(kwick-settings-app PRIVATE KF6::KCMUtilsQuick KF6::KCMUtilsCore)
    target_compile_definitions(kwick-settings-app PRIVATE KWICK_KCM)
endif()
install(TARGETS kwick-settings-app DESTINATION lib/kwick)
