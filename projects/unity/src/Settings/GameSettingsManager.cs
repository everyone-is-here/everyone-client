using System;
using System.IO;
using EveryoneClient.Native;

namespace EveryoneClient.Settings;

public static class GameSettingsManager
{
    public static event Action<GameSettings> OnSettings
    {
        add
        {
            _onSettings += value;
            if (_isLoaded)
            {
                value.Invoke(_settings);
            }
        }
        remove => _onSettings -= value;
    }

    private static GameSettings _settings = new();
    private static Action<GameSettings> _onSettings;
    private static bool _isLoaded;

    public static string GetConfigDirectory()
    {
        var configFilePath = EveryoneBepInPlugin.Instance.Config.ConfigFilePath;
        return Path.GetDirectoryName(configFilePath) ?? string.Empty;
    }

    public static void Load()
    {
        var settings = new GameSettings
        {
            UnitsPerMeter = EveryoneNative.GetUnitsPerMeter(),
            LocalPlayer = GetObjectSearch(EveryoneNative.SearchLocalPlayer),
            MainCamera = GetObjectSearch(EveryoneNative.SearchMainCamera),
            Origin = GetObjectSearch(EveryoneNative.SearchOrigin),
            Rendering = EveryoneNative.GetRenderingSettings(),
        };

        _settings = settings;
        _isLoaded = true;
        _onSettings?.Invoke(_settings);
    }

    private static GameSettings.ObjectSearch GetObjectSearch(int kind)
    {
        return new GameSettings.ObjectSearch
        {
            Include = EveryoneNative.GetSearchQueries(kind, true),
            Exclude = EveryoneNative.GetSearchQueries(kind, false),
        };
    }
}
