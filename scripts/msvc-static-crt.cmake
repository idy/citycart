# Builds raylib (through raylib-sys's CMake build) against the static C runtime on Windows.
set(CMAKE_MSVC_RUNTIME_LIBRARY "MultiThreaded" CACHE STRING "" FORCE)
