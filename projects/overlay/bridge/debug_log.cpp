#include "debug_log.h"

#include <cstdarg>
#include <cstdio>
#include <cstdlib>
#include <mutex>
#include <string>

#if defined(_WIN32)
#include <windows.h>
#endif

namespace
{
    std::mutex g_path_mutex;
    std::string g_path;

    const char* EnvLogPath()
    {
#if defined(_WIN32)
        static char buffer[1024];
        DWORD length = GetEnvironmentVariableA("EVERYONE_OVERLAY_LOG", buffer, static_cast<DWORD>(sizeof(buffer)));
        if (length == 0 || length >= sizeof(buffer))
            return nullptr;
        return buffer;
#else
        return std::getenv("EVERYONE_OVERLAY_LOG");
#endif
    }

#ifdef EVERYONE_OVERLAY_DEBUG_LOG
    // Enabling the diagnostic build is enough to get logs, with no env var to
    // plumb through Steam/Rai Pal. Windows only.
    const char* DefaultLogPath()
    {
        static std::string path;
        static bool resolved = false;
        if (!resolved)
        {
            resolved = true;
#if defined(_WIN32)
            HMODULE module = nullptr;
            if (GetModuleHandleExA(
                    GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
                    reinterpret_cast<LPCSTR>(&DefaultLogPath), &module))
            {
                char buffer[MAX_PATH];
                DWORD length = GetModuleFileNameA(module, buffer, static_cast<DWORD>(sizeof(buffer)));
                if (length > 0 && length < sizeof(buffer))
                {
                    path.assign(buffer, length);
                    size_t slash = path.find_last_of("\\/");
                    if (slash != std::string::npos)
                        path.resize(slash + 1);
                    else
                        path.clear();
                    path += "everyone-native.log";
                }
            }
#endif
        }
        return path.empty() ? nullptr : path.c_str();
    }
#endif
}

void DebugLogSetPath(const char* path)
{
    std::lock_guard<std::mutex> lock(g_path_mutex);
    g_path = path != nullptr ? path : "";
}

void DebugLog(const char* format, ...)
{
    std::string path;
    {
        std::lock_guard<std::mutex> lock(g_path_mutex);
        path = g_path;
    }

    const char* resolved = path.empty() ? EnvLogPath() : path.c_str();
#ifdef EVERYONE_OVERLAY_DEBUG_LOG
    if (resolved == nullptr)
        resolved = DefaultLogPath();
#endif
    if (resolved == nullptr)
        return;

    va_list args;
    va_start(args, format);
    va_list copied;
    va_copy(copied, args);
    const int length = std::vsnprintf(nullptr, 0, format, copied);
    va_end(copied);
    if (length < 0)
    {
        va_end(args);
        return;
    }

    std::string line(static_cast<size_t>(length) + 1, '\0');
    std::vsnprintf(line.data(), line.size(), format, args);
    va_end(args);
    line.back() = '\n';

    std::FILE* file = std::fopen(resolved, "a");
    if (file == nullptr)
        return;

    std::fwrite(line.data(), 1, line.size(), file);
    std::fclose(file);
}
