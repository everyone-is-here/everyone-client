using System;
using System.Collections.Generic;
using System.Linq;
using UnityEngine;
using EveryoneClient.Extensions;

namespace EveryoneClient.Helpers;

public static class GameObjectLookup
{
    private static GameObject[] _activeObjects;
    private static int _activeObjectsFrame = int.MinValue;

    public static GameObject[] AllActive()
    {
        var frame = Time.frameCount;
        if (_activeObjects != null && _activeObjectsFrame == frame) return _activeObjects;

        _activeObjects = UnityHelper.FindObjectsOfType(typeof(GameObject))
            .Select(unityObject => unityObject.As<GameObject>())
            .Where(gameObject => gameObject != null)
            .ToArray();
        _activeObjectsFrame = frame;

        return _activeObjects;
    }

    public static IEnumerable<GameObject> FindByName(string nameOrPath)
    {
        if (nameOrPath.IsNullOrWhiteSpace()) return Enumerable.Empty<GameObject>();

        var activeObjects = AllActive();
        var separator = nameOrPath.IndexOf('/');
        if (separator < 0)
        {
            return activeObjects.Where(gameObject =>
                gameObject != null &&
                gameObject.name.Equals(nameOrPath, StringComparison.OrdinalIgnoreCase));
        }

        var rootName = nameOrPath.Substring(0, separator);
        var childPath = nameOrPath.Substring(separator + 1);
        var matches = new List<GameObject>();

        foreach (var gameObject in activeObjects)
        {
            if (gameObject == null || gameObject.transform.parent != null) continue;
            if (!gameObject.name.Equals(rootName, StringComparison.OrdinalIgnoreCase)) continue;

            if (childPath.Length == 0)
            {
                matches.Add(gameObject);
                continue;
            }

            var child = gameObject.transform.Find(childPath);
            if (child != null) matches.Add(child.gameObject);
        }

        return matches;
    }

    public static IEnumerable<GameObject> FindAllWithTag(string tag)
    {
        if (tag.IsNullOrWhiteSpace()) return Enumerable.Empty<GameObject>();

        var activeObjects = AllActive();
        return activeObjects.Where(gameObject => HasTag(gameObject, tag));
    }

    public static bool HasTag(GameObject gameObject, string tag)
    {
        if (gameObject == null || tag.IsNullOrWhiteSpace()) return false;

        try
        {
            return string.Equals(gameObject.tag, tag, StringComparison.OrdinalIgnoreCase);
        }
        catch (Exception)
        {

            return false;
        }
    }

    public static Component GetComponentOfType(GameObject gameObject, Type componentType)
    {
        if (gameObject == null || componentType == null) return null;
#if CPP
        return gameObject.GetComponent(Il2CppInterop.Runtime.Il2CppType.From(componentType));
#else
        return gameObject.GetComponent(componentType);
#endif
    }
}
