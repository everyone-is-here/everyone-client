using System;
using UnityEngine;

namespace EveryoneClient.Helpers;

#if CPP
using Il2CppInterop.Runtime;
using Type = Il2CppSystem.Type;
#endif

public static class ReflectionHelper
{
    public static Type GetComponentType<TComponent>() where TComponent : Component
    {
#if CPP
        return Il2CppType.Of<TComponent>();
#else
        return typeof(TComponent);
#endif
    }
}