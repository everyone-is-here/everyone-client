using UnityEngine;
using EveryoneClient.Helpers;

namespace EveryoneClient.Extensions;

// Some games have stripped assemblies. This can lead to many missing Unity methods.
// These extensions provide alternatives for some useful Unity methods.
public static class StrippingSafeExtensions
{
    public static TComponent AddComponentSafe<TComponent>(this GameObject gameObject) where TComponent : Component
    {
        return gameObject.AddComponent(ReflectionHelper.GetComponentType<TComponent>()).As<TComponent>();
    }

    public static TComponent GetComponentSafe<TComponent>(this Component componentInstance) where TComponent : Component
    {
        var component = componentInstance.GetComponent(ReflectionHelper.GetComponentType<TComponent>());
        return component ? component.As<TComponent>() : null;
    }

    public static TComponent GetComponentSafe<TComponent>(this GameObject gameObject) where TComponent : Component
    {
        var component = gameObject.GetComponent(ReflectionHelper.GetComponentType<TComponent>());
        return component ? component.As<TComponent>() : null;
    }

    public static TObject As<TObject>(this UnityEngine.Object unityObject) where TObject : UnityEngine.Object
    {
#if CPP
        return unityObject.TryCast<TObject>();
#else
        return unityObject as TObject;
#endif
    }
}