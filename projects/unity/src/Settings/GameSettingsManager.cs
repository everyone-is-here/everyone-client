using System;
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

    public static GameSettings Current => _settings;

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
