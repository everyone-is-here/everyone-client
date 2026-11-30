using System;
using System.IO;
using UnityEngine;
using EveryoneClient.UniverseLib;
using EveryoneClient.Runtime;
using EveryoneClient.Helpers;

namespace EveryoneClient
{
  // partial because VERSION const is generated at build time (check csproj).
  public static partial class EveryoneClientCore
  {
    public const string NAME = "Everyone";
    public const string AUTHOR = "Raicuparta";
    public const string GUID = "com.raicuparta.everyone";

    public static IEveryoneLoader Loader { get; private set; }

    public static HarmonyLib.Harmony Harmony { get; } = new HarmonyLib.Harmony(GUID);

    public static void Init(IEveryoneLoader loader)
    {
      if (Loader != null)
        throw new Exception("EveryoneClientCore is already loaded.");

      Loader = loader;

      try
      {
        Log($"{NAME} {VERSION} initializing...");

        Universe.Init(0, LateInit, new()
        {
          Unhollowed_Modules_Folder = loader.UnhollowedModulesFolder
        });

        UERuntimeHelper.Init();
      }
      catch (Exception ex)
      {
        Loader.OnLogError($"Error during {NAME} initialization: {ex}");
      }
    }

    // Do a delayed setup so that objects aren't destroyed instantly.
    // This can happen for a multitude of reasons.
    // Default delay is 1 second which is usually enough.
    static void LateInit()
    {
      Log($"{NAME} {VERSION} ({Universe.Context}) initialized.");

      EveryoneClientBehaviour.Create();
    }

#region LOGGING

    public static void Log(object message)
    {
      try
      {
        Loader.OnLogMessage(message);
      }
      catch (Exception ex)
      {
        EveryoneBepInPlugin.Instance.LogSource.LogInfo("error logging message: " + ex);
      }
    }

    public static void LogWarning(object message)
    {
      try
      {
        Loader.OnLogWarning(message);
      }
      catch (Exception ex)
      {

        EveryoneBepInPlugin.Instance.LogSource.LogInfo("error logging message: " + ex);
      }
    }

    public static void LogError(object message)
    {
      try
      {
        Loader.OnLogError(message);
      }
      catch (Exception ex)
      {

        EveryoneBepInPlugin.Instance.LogSource.LogInfo("error logging message: " + ex);
      }
    }

    #endregion
  }
}
