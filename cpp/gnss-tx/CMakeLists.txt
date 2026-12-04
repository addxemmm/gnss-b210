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

# Optional HackRF One backend.  Default OFF keeps the UHD-only build unchanged.
option(GNSS_TX_ENABLE_HACKRF "Build the HackRF One Sink when libhackrf is available" OFF)

enable_testing()
add_executable(hackrf_convert_test tests/test_hackrf_convert.cpp)
target_include_directories(hackrf_convert_test PRIVATE src)
add_test(NAME hackrf_convert COMMAND hackrf_convert_test)

add_executable(follow_dir_test tests/test_follow_dir.cpp src/iq_file.cpp)
target_include_directories(follow_dir_test PRIVATE src)
target_link_libraries(follow_dir_test PRIVATE Threads::Threads)
target_compile_options(follow_dir_test PRIVATE -Wall -Wextra)
add_test(NAME follow_dir COMMAND follow_dir_test)

add_executable(tx_stats_test
  tests/test_tx_stats.cpp
  src/options.cpp
  src/sdr_sink.cpp
  src/tx_engine.cpp
)
target_include_directories(tx_stats_test PRIVATE src ${UHD_INCLUDE_DIRS})
target_link_libraries(tx_stats_test PRIVATE ${UHD_LIBRARIES} Threads::Threads)
target_compile_options(tx_stats_test PRIVATE -Wall -Wextra)
add_test(NAME tx_stats COMMAND tx_stats_test)

add_executable(control_file_test
  tests/test_control_file.cpp
  src/options.cpp
  src/sdr_sink.cpp
  src/tx_engine.cpp
  src/iq_file.cpp
)
target_include_directories(control_file_test PRIVATE src ${UHD_INCLUDE_DIRS})
target_link_libraries(control_file_test PRIVATE ${UHD_LIBRARIES} Threads::Threads)
target_compile_options(control_file_test PRIVATE -Wall -Wextra)
add_test(NAME control_file COMMAND control_file_test)

if(GNSS_TX_ENABLE_HACKRF)
  find_package(PkgConfig QUIET)
  if(PkgConfig_FOUND)
    pkg_check_modules(HACKRF QUIET libhackrf)
  endif()
  if(HACKRF_FOUND)
    target_sources(gnss-tx PRIVATE src/hackrf_sink.cpp)
    target_include_directories(gnss-tx PRIVATE ${HACKRF_INCLUDE_DIRS})
    target_link_libraries(gnss-tx PRIVATE ${HACKRF_LIBRARIES})
    target_compile_definitions(gnss-tx PRIVATE GNSS_TX_ENABLE_HACKRF=1)
    message(STATUS "HackRF sink enabled (${HACKRF_VERSION})")
  else()
    message(WARNING "GNSS_TX_ENABLE_HACKRF=ON but libhackrf was not found; "
                    "hackrf driver stays unavailable")
  endif()
endif()
