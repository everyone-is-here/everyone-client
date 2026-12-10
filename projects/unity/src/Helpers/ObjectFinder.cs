using System;
using System.Collections.Generic;
using System.Linq;
using System.Runtime.CompilerServices;
using EveryoneClient.Extensions;
using EveryoneClient.Settings;
using UnityEngine;
using EveryoneClient.UniverseLib;

#if CPP
using EveryoneClient.UniverseLib.Reflection;
#endif

namespace EveryoneClient.Helpers;

public static class ObjectFinder
{
    public static IEnumerable<GameObject> FindObjects(GameSettings.ObjectSearch objectSearch)
    {
        if (objectSearch?.Include == null) return null;

        List<GameObject> foundObjectsResult = new();
        foreach (var query in objectSearch.Include)
        {
            var foundObjectsPart = FindObjects(query, objectSearch.Exclude);
            if (foundObjectsPart != null) foundObjectsResult.AddRange(foundObjectsPart);
        }

        return foundObjectsResult;
    }

    public static GameObject FindObject(GameSettings.ObjectSearch objectSearch)
    {
        if (objectSearch?.Include == null) return null;

        foreach (var query in objectSearch.Include)
        {
            var foundObject = FindObject(query, objectSearch.Exclude);
            if (foundObject != null) return foundObject;
        }

        return null;
    }

    private static GameObject FindObject(GameSettings.SearchQuery query, IEnumerable<GameSettings.SearchQuery> excludeQueries)
    {
        if (query == null) return null;

        if (_cache.TryGetValue(query, out var cached) &&
            TryRefreshCached(cached, query, excludeQueries))
        {
            return cached.Result;
        }

        var foundObjects = FindObjects(query, excludeQueries)?.ToArray();
        if (foundObjects == null || foundObjects.Length == 0) return null;
        var parent = foundObjects[0];
        if (parent == null) return null;

        var result = ApplyChildPath(parent, query.ChildPath);
        _cache[query] = new CachedSearch { Parent = parent, Result = result };
        return result;
    }

    private static readonly Dictionary<GameSettings.SearchQuery, CachedSearch> _cache =
        new(ReferenceComparer.Instance);

    private sealed class CachedSearch
    {
        public GameObject Parent;
        public GameObject Result;
    }

    private sealed class ReferenceComparer : IEqualityComparer<GameSettings.SearchQuery>
    {
        public static readonly ReferenceComparer Instance = new();

        public bool Equals(GameSettings.SearchQuery left, GameSettings.SearchQuery right) =>
            ReferenceEquals(left, right);

        public int GetHashCode(GameSettings.SearchQuery query) =>
            RuntimeHelpers.GetHashCode(query);
    }

    public static void ClearCache()
    {
        _cache.Clear();
    }

    private static bool TryRefreshCached(CachedSearch cached, GameSettings.SearchQuery query,
        IEnumerable<GameSettings.SearchQuery> excludeQueries)
    {
        var parent = cached.Parent;
        if (parent == null || !parent.activeInHierarchy) return false;
        if (!MatchesQuery(parent, query) || IsObjectExcluded(parent, excludeQueries)) return false;

        cached.Result = ApplyChildPath(parent, query.ChildPath);
        return true;
    }

    private static GameObject ApplyChildPath(GameObject parent, string childPath)
    {
        if (childPath.IsNullOrWhiteSpace()) return parent;

        var child = parent.transform.Find(childPath);
        return child == null ? parent : child.gameObject;
    }

    private static bool MatchesQuery(GameObject gameObject, GameSettings.SearchQuery query)
    {
        var byComponent = !query.Component.IsNullOrWhiteSpace();
        var byTag = !query.Tag.IsNullOrWhiteSpace();
        var byObjectName = !query.ObjectName.IsNullOrWhiteSpace();
        if (!byComponent && !byTag && !byObjectName) return false;

        if (query.Component == GameSettings.MainCameraQuery)
        {
            return EveryoneClientBehaviour.MainCamera != null &&
                   EveryoneClientBehaviour.MainCamera.gameObject == gameObject;
        }

        if (query.Component == GameSettings.PlayerQuery)
        {
            return GameObjectLookup.HasTag(gameObject, "Player");
        }

        if (byComponent)
        {
            var componentType = ReflectionUtility.GetTypeByName(query.Component);
            if (componentType == null ||
                GameObjectLookup.GetComponentOfType(gameObject, componentType) == null)
            {
                return false;
            }
        }

        if (byTag && !GameObjectLookup.HasTag(gameObject, query.Tag)) return false;

        if (byObjectName &&
            !gameObject.name.Equals(query.ObjectName, StringComparison.OrdinalIgnoreCase))
        {
            return false;
        }

        return true;
    }

    private static bool IsObjectExcluded(GameObject gameObject, IEnumerable<GameSettings.SearchQuery> exclude)
    {
        if (exclude == null) return false;

        foreach (var query in exclude)
        {
            if (query == null) continue;

            if (MatchesTag(gameObject, query.Tag) ||
                MatchesObjectName(gameObject, query.ObjectName) ||
                MatchesComponent(gameObject, query.Component))
            {
                return true;
            }
        }

        return false;
    }

    private static bool MatchesComponent(GameObject gameObject, string componentName)
    {
        if (componentName.IsNullOrWhiteSpace()) return false;

        // GetComponent(string) is span-marshalled (and broken) on Unity 6.2; use the Type overload.
        var componentType = ReflectionUtility.GetTypeByName(componentName);
        return componentType != null && GameObjectLookup.GetComponentOfType(gameObject, componentType) != null;
    }

    private static bool MatchesObjectName(GameObject gameObject, string objectName)
    {
        return !objectName.IsNullOrWhiteSpace() &&
               gameObject.name.Equals(objectName, StringComparison.OrdinalIgnoreCase);
    }

    private static bool MatchesTag(GameObject gameObject, string tag)
    {
        return GameObjectLookup.HasTag(gameObject, tag);
    }

    public static IEnumerable<GameObject> FindObjects(GameSettings.SearchQuery query,
        IEnumerable<GameSettings.SearchQuery> excludeQueries)
    {
        if (query == null) return null;

        if (query.Component == GameSettings.MainCameraQuery)
        {
            var camera = EveryoneClientBehaviour.MainCamera;
            if (camera == null) return null;
            return new[] { camera.gameObject }
                .Where(foundObject => !IsObjectExcluded(foundObject, excludeQueries));
        }

        if (query.Component == GameSettings.PlayerQuery)
        {
            var players = GameObjectLookup.FindAllWithTag("Player");
            return players?.Where(foundObject =>
                foundObject != null && !IsObjectExcluded(foundObject, excludeQueries));
        }

        var byComponent = !query.Component.IsNullOrWhiteSpace();
        var byTag = !query.Tag.IsNullOrWhiteSpace();
        var byObjectName = !query.ObjectName.IsNullOrWhiteSpace();

        // GameObject.Find / FindGameObjectsWithTag are span-marshalled on Unity 6.2 and throw
        // MissingMethodException in the generated interop wrapper, so use the span-free lookups.
        IEnumerable<GameObject> foundGameObjects;
        if (byComponent) foundGameObjects = FindObjectsByComponent(query.Component);
        else if (byTag) foundGameObjects = GameObjectLookup.FindAllWithTag(query.Tag);
        else if (byObjectName) foundGameObjects = GameObjectLookup.FindByName(query.ObjectName);
        else return null;

        if (foundGameObjects == null) return null;

        if (byComponent && byTag)
        {
            foundGameObjects = foundGameObjects.Where(foundObject => MatchesTag(foundObject, query.Tag));
        }

        if ((byComponent && byObjectName) || (byTag && byObjectName))
        {
            foundGameObjects = foundGameObjects
                .Where(foundObject =>
                    foundObject.name.Equals(query.ObjectName, StringComparison.OrdinalIgnoreCase));
        }

        return foundGameObjects.Where(foundObject =>
            foundObject != null && !IsObjectExcluded(foundObject, excludeQueries));
    }

    private static IEnumerable<GameObject> FindObjectsByComponent(string componentName)
    {
        var componentType = ReflectionUtility.GetTypeByName(componentName);
        if (componentType == null)
        {
            EveryoneClientCore.Log($"Failed to find component type with name \"{componentName}\"");
            return null;
        }

        return UnityHelper
            .FindObjectsOfType(componentType)
            .Select(componentObject => componentObject.As<Component>()?.gameObject)
            .Where(gameObject => gameObject != null);
    }
}