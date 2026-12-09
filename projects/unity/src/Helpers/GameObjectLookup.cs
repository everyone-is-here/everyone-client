using System;
using System.Collections.Generic;
using System.Linq;
using UnityEngine;
using EveryoneClient.Extensions;

namespace EveryoneClient.Helpers;

/// <summary>
/// Span-free alternatives to Unity's string-based object lookup APIs.
///
/// Unity 6000.2 changed <see cref="GameObject.Find"/>, FindGameObjectsWithTag and
/// GetComponent(string) to marshal their string argument through System.ReadOnlySpan&lt;char&gt;.
/// Il2CppInterop's generated proxies transpile those wrapper bodies into C# calls to
/// Il2CppSystem.ReadOnlySpan&lt;T&gt;.GetPinnableReference(), which cannot be resolved on those
/// builds (MissingMethodException: "Method not found: '!0 ByRef
/// Il2CppSystem.ReadOnlySpan`1.GetPinnableReference()'"), so the original APIs throw even though
/// every underlying native icall is intact.
///
/// Everything below uses only span-free primitives that exist from Unity 4 through Unity 6:
///  - Object.FindObjectsOfType(Type): a plain icall returning active objects only, which is the
///    same set GameObject.Find / FindGameObjectsWithTag scan.
///  - Object.name / GameObject.tag: plain properties.
///  - Transform.parent / Transform.Find: Transform.Find is a regular method body, not a
///    span-marshalled wrapper, so ChildPath resolution keeps working unchanged on Unity 6.2.
///
/// This also matches the config schema: ObjectName is a case-insensitive object name, while
/// hierarchy paths (ChildA/ChildB) belong in ChildPath.
/// </summary>
public static class GameObjectLookup
{
    private static GameObject[] _activeObjects;
    private static int _activeObjectsFrame = int.MinValue;

    /// <summary>
    /// All active GameObjects in the loaded scenes (inactive objects excluded, matching
    /// GameObject.Find semantics). Cached for the current frame so a search which combines
    /// Include/Exclude queries only scans the scene once.
    /// </summary>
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

    /// <summary>
    /// Equivalent of <see cref="GameObject.Find(string)"/>. Accepts a plain name
    /// (case-insensitive, per the ObjectName schema) or a "Root/Child/Leaf" path, which is
    /// resolved against the scene roots with Transform.Find exactly like GameObject.Find did.
    /// </summary>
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

    /// <summary>Equivalent of <see cref="GameObject.FindGameObjectsWithTag(string)"/>.</summary>
    public static IEnumerable<GameObject> FindAllWithTag(string tag)
    {
        if (tag.IsNullOrWhiteSpace()) return Enumerable.Empty<GameObject>();

        var activeObjects = AllActive();
        return activeObjects.Where(gameObject => HasTag(gameObject, tag));
    }

    /// <summary>
    /// Tag check without CompareTag/FindGameObjectsWithTag (both go through the same
    /// span-marshalled string path on Unity 6.2). Tags are compared case-insensitively, the
    /// same way GameSettings and the Inspector treat them.
    /// </summary>
    public static bool HasTag(GameObject gameObject, string tag)
    {
        if (gameObject == null || tag.IsNullOrWhiteSpace()) return false;

        try
        {
            return string.Equals(gameObject.tag, tag, StringComparison.OrdinalIgnoreCase);
        }
        catch (Exception)
        {
            // Reading the tag throws when it isn't declared in the project; treat as no match.
            return false;
        }
    }

    /// <summary>
    /// GetComponent(Type) wrapper, used instead of GetComponent(string), which is
    /// span-marshalled (and therefore broken) on Unity 6.2.
    /// </summary>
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
