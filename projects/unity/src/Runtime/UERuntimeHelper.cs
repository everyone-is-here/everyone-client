using System;

namespace EveryoneClient.Runtime
{
    public abstract class UERuntimeHelper
    {
        public static UERuntimeHelper Instance;

        public static void Init()
        {
#if CPP
            Instance = new Il2CppHelper();
#else
            Instance = new MonoHelper();
#endif
            try
            {
                Instance.SetupEvents();
            }
            catch (Exception ex)
            {
                EveryoneClientCore.LogWarning($"Failed to set up runtime helper events: {ex}");
            }
        }

        public abstract void SetupEvents();
    }
}
