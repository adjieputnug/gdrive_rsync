cmake_minimum_required(VERSION 3.16)
project(gdrive_overlay LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_AUTOMOC ON)

find_package(Qt6 REQUIRED COMPONENTS Core DBus)
find_package(KF6KIO REQUIRED)

add_library(gdrive_overlay MODULE gdrive_overlay.cpp)
set_target_properties(gdrive_overlay PROPERTIES PREFIX "")

target_link_libraries(gdrive_overlay
    PRIVATE
        Qt6::Core
        Qt6::DBus
        KF6::KIOCore
)
