# Cross-compile the embedded overlay for 32-bit x86 Linux.
#
# The compilers come from the environment: the Nix dev shell provides wrappers
# that carry the i686 include/library paths, so nothing 64-bit leaks in. On a
# distro that ships an i686 cross toolchain on PATH, the i686-linux-gnu-gcc/g++
# defaults are used instead.
set(CMAKE_SYSTEM_NAME Linux)
set(CMAKE_SYSTEM_PROCESSOR i686)

if(DEFINED ENV{EVERYONE_I686_CC})
  set(CMAKE_C_COMPILER "$ENV{EVERYONE_I686_CC}")
else()
  set(CMAKE_C_COMPILER i686-linux-gnu-gcc)
endif()

if(DEFINED ENV{EVERYONE_I686_CXX})
  set(CMAKE_CXX_COMPILER "$ENV{EVERYONE_I686_CXX}")
else()
  set(CMAKE_CXX_COMPILER i686-linux-gnu-g++)
endif()
