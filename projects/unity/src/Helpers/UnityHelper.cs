using EveryoneClient.Extensions;
using Object = UnityEngine.Object;
using EveryoneClient.UniverseLib;
using System.Collections.Generic;
using UnityEngine;
using System;
using System.Linq;

namespace EveryoneClient.Helpers;

public static class UnityHelper
{
    private static string _previousSceneName;
    private static int _cachedSceneHash;

    public static string GetSceneName()
    {
#pragma warning disable CS0618
        // Application.loadedLevelName is obsolete, but we use it to keep ancient Unity versions compatible.
        return Application.loadedLevelName;
#pragma warning restore CS0618
    }

    public static int GetScene()
    {
        var sceneName = GetSceneName();

        if (sceneName == _previousSceneName) return _cachedSceneHash;

        _cachedSceneHash = sceneName.GetDeterministicHashCode();
        _previousSceneName = sceneName;

        return _cachedSceneHash;
    }

    public static IEnumerable<Object> FindObjectsOfType(Type type)
    {
#if CPP
        return Object.FindObjectsOfType(Il2CppInterop.Runtime.Il2CppType.From(type)).ToArray();
#else
        return Object.FindObjectsOfType(type);
#endif
    }

    public static TObject FindObjectOfType<TObject>() where TObject : Object
    {
        var firstObject = FindObjectsOfType(typeof(TObject))
            .FirstOrDefault(gameObject => gameObject.As<Behaviour>().enabled);

        return firstObject == null ? null : firstObject.As<TObject>();
    }

    public static bool TypeExists(string typeName, bool requireConstructor = false)
    {
        var type = ReflectionUtility.GetTypeByName(typeName);
        if (type == null) return false;

        return !requireConstructor || type.GetConstructors().Length > 0;
    }
}
