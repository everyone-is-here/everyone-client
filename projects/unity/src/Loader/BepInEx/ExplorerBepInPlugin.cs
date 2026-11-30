#if BIE
using System;
using System.Diagnostics;
using System.IO;
using BepInEx;
using BepInEx.Logging;
using HarmonyLib;
#if CPP
#if BIPUNITY
using BepInEx.Unity.IL2CPP;
#else
using BepInEx.IL2CPP;
#endif
#endif
#if MONO
#if BIPUNITY
using BepInEx.Unity.Mono;
#endif
#endif

namespace EveryoneClient
{
    [BepInPlugin(EveryoneClientCore.GUID, EveryoneClientCore.NAME, EveryoneClientCore.VERSION)]

    public class EveryoneBepInPlugin :
#if MONO
        BaseUnityPlugin
#else
        BasePlugin
#endif
        , IEveryoneLoader
    {
        public static EveryoneBepInPlugin Instance;

        public ManualLogSource LogSource
#if MONO
            => Logger;
#else
            => Log;
#endif
        const string IL2CPP_LIBS_FOLDER = "interop";
        public string UnhollowedModulesFolder => Path.Combine(Paths.BepInExRootPath, IL2CPP_LIBS_FOLDER);

        public Harmony HarmonyInstance => s_harmony;
        private static readonly Harmony s_harmony = new(EveryoneClientCore.GUID);

        private void Init()
        {
            Instance = this;
            EveryoneClientCore.Init(this);
        }

        void IEveryoneLoader.OnLogMessage(object message)
        {
            LogSource.LogInfo(message);
        }

        void IEveryoneLoader.OnLogWarning(object message)
        {
            LogSource.LogWarning(message);
        }

        void IEveryoneLoader.OnLogError(object message)
        {
            LogSource.LogError(message);
        }

#if MONO // Mono
        internal void Awake()
        {
            Init();
        }

#else   // Il2Cpp
        public override void Load()
        {
            Init();
        }
#endif
    }
}
#endif