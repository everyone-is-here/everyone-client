set(TARGET EveryoneClient)

add_library(${TARGET} SHARED
    dllmain.cpp
)

target_include_directories(${TARGET} PRIVATE .)
target_link_libraries(${TARGET} PUBLIC UE4SS)

target_compile_definitions(${TARGET} PRIVATE
    EVERYONE_CLIENT_VERSION="${EVERYONE_CLIENT_VERSION}"
)