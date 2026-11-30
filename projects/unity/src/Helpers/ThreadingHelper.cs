using System;
#if CPP
using EveryoneClient.UniverseLib.Runtime.Il2Cpp;
#else
using System.Threading;
#endif

namespace EveryoneClient.Helpers;

public static class ThreadingHelper
{
    public static void StartThread(Action entryPoint)
    {
#if CPP
        Il2CppThreadingHelper.StartThread(entryPoint);
#else
        new Thread(entryPoint.Invoke).Start();
#endif
    }
}