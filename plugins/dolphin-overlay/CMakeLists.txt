cmake_minimum_required(VERSION 3.16)
project(gdrive_overlay LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_AUTOMOC ON)

find_package(ECM REQUIRED NO_MODULE)
set(CMAKE_MODULE_PATH ${ECM_MODULE_PATH})

include(KDEInstallDirs)
include(KDECMakeSettings)
include(KDECompilerSettings NO_POLICY_SCOPE)

find_package(Qt6 REQUIRED COMPONENTS Core DBus)
find_package(KF6 REQUIRED COMPONENTS CoreAddons KIO)

set(CMAKE_LIBRARY_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/lib")

kcoreaddons_add_plugin(gdrive_overlay
    SOURCES gdrive_overlay.cpp
    INSTALL_NAMESPACE "kf6/overlayicon"
)

target_link_libraries(gdrive_overlay
    PRIVATE
        Qt6::Core
        Qt6::DBus
        KF6::CoreAddons
        KF6::KIOCore
)
