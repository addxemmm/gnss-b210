cmake_minimum_required(VERSION 3.20)
project(gnss-tx LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)

find_package(UHD REQUIRED)
find_package(Threads REQUIRED)

add_executable(gnss-tx
  src/main.cpp
  src/options.cpp
  src/iq_file.cpp
  src/sdr_sink.cpp
  src/tx_engine.cpp
)
target_include_directories(gnss-tx PRIVATE ${UHD_INCLUDE_DIRS})
target_link_libraries(gnss-tx PRIVATE ${UHD_LIBRARIES} Threads::Threads)
target_compile_options(gnss-tx PRIVATE -Wall -Wextra)
