#include "overlay_paths.h"

#include <mutex>
#include <string>

namespace
{
    std::mutex g_mutex;
    std::string g_log_path;
    std::string g_ini_path;

    std::string JoinPath(const std::string& directory, const char* leaf)
    {
        if (directory.empty())
            return {};
        if (directory.back() == '/' || directory.back() == '\\')
            return directory + leaf;
        return directory + "/" + leaf;
    }
}

void EveryoneOverlaySetNativeDir(const char* native_dir)
{
    std::lock_guard<std::mutex> lock(g_mutex);
    if (native_dir == nullptr || *native_dir == '\0')
    {
        g_log_path.clear();
        g_ini_path.clear();
        return;
    }

    std::string directory(native_dir);
    g_log_path = JoinPath(directory, "logs/everyone-native.log");
    g_ini_path = JoinPath(directory, "imgui.ini");
}

const char* EveryoneOverlayLogPath(void)
{
    std::lock_guard<std::mutex> lock(g_mutex);
    return g_log_path.empty() ? nullptr : g_log_path.c_str();
}

const char* EveryoneOverlayIniPath(void)
{
    std::lock_guard<std::mutex> lock(g_mutex);
    return g_ini_path.empty() ? nullptr : g_ini_path.c_str();
}
