cmake_minimum_required(VERSION 3.20)
project(gnss-tx LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

find_package(UHD REQUIRED)

add_executable(gnss-tx src/main.cpp)
target_link_libraries(gnss-tx PRIVATE uhd::uhd)
target_compile_options(gnss-tx PRIVATE -Wall -Wextra)
