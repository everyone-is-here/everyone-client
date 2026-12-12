using System;
using System.Collections.Generic;
using System.Linq;
using System.Text;
using EveryoneClient.Extensions;
using EveryoneClient.Native;
using EveryoneClient.Players;
using EveryoneClient.Settings;
using EveryoneClient.UniverseLib;
using UnityEngine;
using UnityEngine.SceneManagement;

namespace EveryoneClient.Helpers;

public static class Inspector
{
    private const int MaxSearchMatches = 200;
    private const int MaxRootNames = 40;
    private const int MaxDontDestroyRoots = 100;
    private const string DontDestroySceneName = "DontDestroyOnLoad";

    private static readonly List<Scene> LoadedScenes = new();
    private static readonly List<GameObject> DontDestroyRoots = new();
    private static readonly HashSet<int> SeenRoots = new();

    public static string Inspect()
    {
        try
        {
            return InspectCore();
        }
        catch (Exception exception)
        {
            return Error(exception);
        }
    }

    private static string InspectCore()
    {
        var builder = new StringBuilder();
        GatherScenes();

        var playerSource = string.Empty;
        var player = ResolvePlayer(out playerSource);
        var cameraSource = string.Empty;
        var camera = ResolveCamera(out cameraSource);

        builder.Append("{\"engine\":\"unity\"");
        builder.Append(",\"unity_version\":\"").Append(Escape(Application.unityVersion)).Append('"');
        builder.Append(",\"capabilities\":{");
        builder.Append("\"scenes\":true,\"additive_scenes\":true,\"dont_destroy_on_load\":true");
        builder.Append(",\"inactive_objects\":true,\"hierarchy_paths\":true,\"tags\":true");
        builder.Append(",\"components\":true,\"transforms\":true,\"child_paths\":true");
        builder.Append(",\"component_hierarchy\":true}");
        builder.Append(",\"active_scene\":\"").Append(Escape(SceneManager.GetActiveScene().name)).Append('"');

        builder.Append(",\"scenes\":[");
        for (var index = 0; index < LoadedScenes.Count; index++)
        {
            if (index > 0) builder.Append(',');
            AppendSceneSummary(builder, LoadedScenes[index]);
        }
        builder.Append(']');

        builder.Append(",\"dont_destroy_on_load\":[");
        var shownRoots = Math.Min(DontDestroyRoots.Count, MaxDontDestroyRoots);
        for (var index = 0; index < shownRoots; index++)
        {
            if (index > 0) builder.Append(',');
            AppendRootSummary(builder, DontDestroyRoots[index]);
        }
        builder.Append(']');
        builder.Append(",\"dont_destroy_on_load_count\":").Append(DontDestroyRoots.Count);
        builder.Append(",\"dont_destroy_on_load_truncated\":")
            .Append(DontDestroyRoots.Count > shownRoots ? "true" : "false");

        builder.Append(",\"player_source\":\"").Append(Escape(playerSource)).Append('"');
        builder.Append(",\"player\":");
        AppendObjectOrNull(builder, player, null);
        builder.Append(",\"player_search\":");
        AppendSearch(builder, GameSettingsManager.Current.LocalPlayer);

        builder.Append(",\"camera_source\":\"").Append(Escape(cameraSource)).Append('"');
        builder.Append(",\"camera\":");
        AppendObjectOrNull(builder, camera, null);
        builder.Append(",\"camera_search\":");
        AppendSearch(builder, GameSettingsManager.Current.MainCamera);

        builder.Append('}');
        return builder.ToString();
    }

    private static GameObject ResolvePlayer(out string source)
    {
        source = "local_player";
        try
        {
            var instance = LocalPlayer.Instance;
            if (instance != null) return instance.gameObject;
        }
        catch (Exception)
        {
        }

        source = "config";
        var configured = ObjectFinder.FindObject(GameSettingsManager.Current.LocalPlayer);
        if (configured != null) return configured;

        source = "audio_listener";
        var listener = UnityHelper.FindObjectOfType<AudioListener>();
        if (listener != null) return listener.gameObject;

        source = "main_camera";
        if (EveryoneClientBehaviour.MainCamera != null) return EveryoneClientBehaviour.MainCamera.gameObject;

        source = "camera_main";
        if (Camera.main != null) return Camera.main.gameObject;

        source = string.Empty;
        return null;
    }

    private static GameObject ResolveCamera(out string source)
    {
        source = "main_camera";
        if (EveryoneClientBehaviour.MainCamera != null) return EveryoneClientBehaviour.MainCamera.gameObject;

        source = "config";
        var configured = ObjectFinder.FindObject(GameSettingsManager.Current.MainCamera);
        if (configured != null) return configured;

        source = "camera_main";
        if (Camera.main != null) return Camera.main.gameObject;

        source = "audio_listener";
        var listener = UnityHelper.FindObjectOfType<AudioListener>();
        return listener != null ? listener.gameObject : null;
    }

    public static string Search(int id)
    {
        try
        {
            return SearchCore(id);
        }
        catch (Exception exception)
        {
            return Error(exception);
        }
    }

    private static string SearchCore(int id)
    {
        var include = EveryoneNative.GetInspectionQueries(id, true);
        var exclude = EveryoneNative.GetInspectionQueries(id, false);
        var objects = AllObjects();
        var matchLimit = EveryoneNative.GetInspectionLimit(id);
        if (matchLimit <= 0) matchLimit = MaxSearchMatches;
        matchLimit = Math.Max(1, Math.Min(matchLimit, 500));
        var seen = new HashSet<int>();
        var results = new List<string>();
        var total = 0;
        var childPathRequested = false;
        var childPathResolvedCount = 0;
        var childPathMissingCount = 0;

        foreach (var query in include)
        {
            foreach (var gameObject in objects)
            {
                if (gameObject == null || !Matches(gameObject, query) || IsExcluded(gameObject, exclude)) continue;

                var resolved = gameObject;
                var childPath = query.ChildPath ?? string.Empty;
                var childPathResolved = false;
                var childPathMissing = !childPath.IsNullOrWhiteSpace();
                if (!childPath.IsNullOrWhiteSpace())
                {
                    childPathRequested = true;
                    var child = gameObject.transform.Find(childPath);
                    if (child != null)
                    {
                        resolved = child.gameObject;
                        childPathResolved = true;
                        childPathMissing = false;
                    }
                }

                if (!seen.Add(resolved.GetInstanceID())) continue;
                total++;
                if (childPathRequested)
                {
                    if (childPathResolved) childPathResolvedCount++;
                    else if (childPathMissing) childPathMissingCount++;
                }

                if (results.Count < matchLimit)
                {
                    results.Add(Describe(resolved, gameObject, childPath, childPathResolved, childPathMissing, query));
                }
            }
        }

        var truncated = total > results.Count;
        var builder = new StringBuilder();
        builder.Append("{\"engine\":\"unity\",\"matches\":[");
        for (var index = 0; index < results.Count; index++)
        {
            if (index > 0) builder.Append(',');
            builder.Append(results[index]);
        }
        builder.Append(']');
        builder.Append(",\"total\":").Append(total);
        builder.Append(",\"truncated\":").Append(truncated ? "true" : "false");
        if (childPathRequested)
        {
            builder.Append(",\"child_path_resolved_count\":").Append(childPathResolvedCount);
            builder.Append(",\"child_path_missing_count\":").Append(childPathMissingCount);
        }
        builder.Append(",\"limitations\":[");
        builder.Append("\"Search scans every loaded scene, DontDestroyOnLoad, and inactive objects.\"");
        builder.Append(",\"ChildPath is resolved with Transform.Find. A miss falls back to the matched parent; each match reports child_path_resolved and child_path_missing.\"");
        builder.Append(']');
        if (childPathMissingCount > 0)
        {
            builder.Append(",\"warnings\":[\"ChildPath missed for ")
                .Append(childPathMissingCount)
                .Append(" match(es); those results are the parent object, not the requested child. Fix the ChildPath before using the query.\"]");
        }
        builder.Append('}');
        return builder.ToString();
    }

    public static string List(int id)
    {
        try
        {
            return ListCore(id);
        }
        catch (Exception exception)
        {
            return Error(exception);
        }
    }

    private static string ListCore(int id)
    {
        var objects = AllObjects();
        var offset = Math.Max(0, EveryoneNative.GetInspectionOffset(id));
        var limit = EveryoneNative.GetInspectionLimit(id);
        if (limit <= 0) limit = 200;
        var end = Math.Min(objects.Count, offset + limit);

        var builder = new StringBuilder();
        builder.Append("{\"engine\":\"unity\"");
        builder.Append(",\"offset\":").Append(offset);
        builder.Append(",\"limit\":").Append(limit);
        builder.Append(",\"total\":").Append(objects.Count);
        builder.Append(",\"next_offset\":");
        if (end < objects.Count) builder.Append(end);
        else builder.Append("null");
        builder.Append(",\"objects\":[");
        for (var index = offset; index < end; index++)
        {
            if (index > offset) builder.Append(',');
            builder.Append(Describe(objects[index], null, string.Empty, false, false, null));
        }
        builder.Append("]}");
        return builder.ToString();
    }

    public static string ListChildren(int id)
    {
        try
        {
            return ListChildrenCore(id);
        }
        catch (Exception exception)
        {
            return Error(exception);
        }
    }

    private static string ListChildrenCore(int id)
    {
        var filter = EveryoneNative.GetInspectionFilter(id);
        var requestedPath = NormalizePath(filter.PathText);
        var nameContains = filter.NameText ?? string.Empty;
        var depth = filter.Depth;
        var offset = Math.Max(0, EveryoneNative.GetInspectionOffset(id));
        var limit = EveryoneNative.GetInspectionLimit(id);
        if (limit <= 0) limit = 200;

        var objects = AllObjects();
        var parent = FindParent(objects, requestedPath, out var matchKind, out var ambiguous);

        var builder = new StringBuilder();
        builder.Append("{\"engine\":\"unity\"");
        builder.Append(",\"requested_path\":\"").Append(Escape(requestedPath)).Append('"');
        builder.Append(",\"name_contains\":\"").Append(Escape(nameContains)).Append('"');
        builder.Append(",\"depth\":").Append(depth);
        if (parent == null)
        {
            builder.Append(",\"parent_found\":false");
            builder.Append(",\"error\":\"Parent path not found or ambiguous. Use a path exactly as returned by inspect or search_objects, or a unique trailing path.\"");
            builder.Append(",\"ambiguous_paths\":[");
            for (var index = 0; index < ambiguous.Count; index++)
            {
                if (index > 0) builder.Append(',');
                builder.Append('"').Append(Escape(ambiguous[index])).Append('"');
            }
            builder.Append("]}");
            return builder.ToString();
        }

        var parentPath = PathFor(parent.transform);
        var children = new List<GameObject>();
        CollectChildren(parent.transform, depth <= 0 ? int.MaxValue : depth, nameContains, children);
        var total = children.Count;
        var end = Math.Min(total, offset + limit);

        builder.Append(",\"parent_found\":true");
        builder.Append(",\"parent_path\":\"").Append(Escape(parentPath)).Append('"');
        builder.Append(",\"match\":\"").Append(matchKind).Append('"');
        builder.Append(",\"offset\":").Append(offset);
        builder.Append(",\"limit\":").Append(limit);
        builder.Append(",\"total\":").Append(total);
        builder.Append(",\"next_offset\":");
        if (end < total) builder.Append(end);
        else builder.Append("null");
        builder.Append(",\"children\":[");
        for (var index = offset; index < end; index++)
        {
            if (index > offset) builder.Append(',');
            builder.Append(Describe(children[index], null, string.Empty, false, false, null, parentPath));
        }
        builder.Append("]}");
        return builder.ToString();
    }

    private static GameObject FindParent(List<GameObject> objects, string requestedPath, out string matchKind, out List<string> ambiguous)
    {
        matchKind = "exact";
        ambiguous = new List<string>();
        if (string.IsNullOrEmpty(requestedPath)) return null;

        foreach (var gameObject in objects)
        {
            if (string.Equals(PathFor(gameObject.transform), requestedPath, StringComparison.OrdinalIgnoreCase))
            {
                return gameObject;
            }
        }

        var suffix = "/" + requestedPath;
        var suffixMatches = new List<GameObject>();
        foreach (var gameObject in objects)
        {
            var path = PathFor(gameObject.transform);
            if (path.EndsWith(suffix, StringComparison.OrdinalIgnoreCase) ||
                string.Equals(gameObject.name, requestedPath, StringComparison.OrdinalIgnoreCase))
            {
                suffixMatches.Add(gameObject);
            }
        }

        if (suffixMatches.Count == 1)
        {
            matchKind = "suffix";
            return suffixMatches[0];
        }

        foreach (var gameObject in suffixMatches)
        {
            ambiguous.Add(PathFor(gameObject.transform));
        }
        return null;
    }

    private static void CollectChildren(Transform parent, int remainingDepth, string nameContains, List<GameObject> result)
    {
        for (var index = 0; index < parent.childCount; index++)
        {
            var child = parent.GetChild(index);
            if (child == null) continue;
            var childObject = child.gameObject;
            if (nameContains.IsNullOrWhiteSpace() ||
                childObject.name.IndexOf(nameContains, StringComparison.OrdinalIgnoreCase) >= 0)
            {
                result.Add(childObject);
            }
            if (remainingDepth > 1)
            {
                CollectChildren(child, remainingDepth - 1, nameContains, result);
            }
        }
    }

    private static string NormalizePath(string path)
    {
        if (string.IsNullOrEmpty(path)) return string.Empty;
        return path.Trim().Trim('/').Replace('\\', '/');
    }

    private static string RelativePath(string parentPath, Transform transform)
    {
        var fullPath = PathFor(transform);
        var prefix = parentPath + "/";
        return fullPath.StartsWith(prefix, StringComparison.OrdinalIgnoreCase)
            ? fullPath.Substring(prefix.Length)
            : transform.gameObject.name;
    }

    public static string DumpSceneText()
    {
        GatherScenes();
        var builder = new StringBuilder();

        foreach (var scene in LoadedScenes)
        {
            builder.Append("--- ").Append(scene.name).Append(" ---").AppendLine();
            foreach (var root in scene.GetRootGameObjects())
            {
                AppendTransformText(builder, root.transform, 0);
            }
        }

        if (DontDestroyRoots.Count > 0)
        {
            builder.Append("--- ").Append(DontDestroySceneName).Append(" ---").AppendLine();
            foreach (var root in DontDestroyRoots)
            {
                AppendTransformText(builder, root.transform, 0);
            }
        }

        return builder.ToString();
    }

    private static void GatherScenes()
    {
        LoadedScenes.Clear();
        DontDestroyRoots.Clear();
        SeenRoots.Clear();

        for (var index = 0; index < SceneManager.sceneCount; index++)
        {
            var scene = SceneManager.GetSceneAt(index);
            if (!scene.IsValid()) continue;
            LoadedScenes.Add(scene);
            foreach (var root in scene.GetRootGameObjects())
            {
                if (root != null) SeenRoots.Add(root.GetInstanceID());
            }
        }

        try
        {
            foreach (var gameObject in RuntimeHelper.FindObjectsOfTypeAll<GameObject>())
            {
                if (gameObject == null || gameObject.transform.parent != null) continue;
                if (gameObject.scene.name != DontDestroySceneName) continue;
                if (!SeenRoots.Add(gameObject.GetInstanceID())) continue;
                DontDestroyRoots.Add(gameObject);
            }
        }
        catch (Exception)
        {
        }
    }

    private static List<GameObject> AllObjects()
    {
        GatherScenes();
        var result = new List<GameObject>();
        var seen = new HashSet<int>();

        foreach (var scene in LoadedScenes)
        {
            foreach (var root in scene.GetRootGameObjects())
            {
                Collect(root, result, seen);
            }
        }

        foreach (var root in DontDestroyRoots)
        {
            Collect(root, result, seen);
        }

        return result;
    }

    private static void Collect(GameObject gameObject, List<GameObject> result, HashSet<int> seen)
    {
        if (gameObject == null || !seen.Add(gameObject.GetInstanceID())) return;
        result.Add(gameObject);
        var transform = gameObject.transform;
        for (var index = 0; index < transform.childCount; index++)
        {
            Collect(transform.GetChild(index).gameObject, result, seen);
        }
    }

    private static bool Matches(GameObject gameObject, GameSettings.SearchQuery query)
    {
        if (query == null) return false;

        if (query.Component == GameSettings.MainCameraQuery)
        {
            return EveryoneClientBehaviour.MainCamera != null &&
                   EveryoneClientBehaviour.MainCamera.gameObject == gameObject;
        }

        if (query.Component == GameSettings.PlayerQuery)
        {
            return SafeTag(gameObject).Equals("Player", StringComparison.OrdinalIgnoreCase);
        }

        if (!query.Component.IsNullOrWhiteSpace() && !ComponentMatches(gameObject, query.Component)) return false;
        if (!query.Tag.IsNullOrWhiteSpace() && !SafeTag(gameObject).Equals(query.Tag, StringComparison.OrdinalIgnoreCase)) return false;
        if (!query.ObjectName.IsNullOrWhiteSpace() &&
            !gameObject.name.Equals(query.ObjectName, StringComparison.OrdinalIgnoreCase)) return false;

        return !query.Component.IsNullOrWhiteSpace()
            || !query.Tag.IsNullOrWhiteSpace()
            || !query.ObjectName.IsNullOrWhiteSpace();
    }

    private static bool IsExcluded(GameObject gameObject, GameSettings.SearchQuery[] exclude)
    {
        if (exclude == null) return false;
        foreach (var query in exclude)
        {
            if (query == null) continue;
            if (!query.Component.IsNullOrWhiteSpace() && ComponentMatches(gameObject, query.Component)) return true;
            if (!query.Tag.IsNullOrWhiteSpace() && SafeTag(gameObject).Equals(query.Tag, StringComparison.OrdinalIgnoreCase)) return true;
            if (!query.ObjectName.IsNullOrWhiteSpace() &&
                gameObject.name.Equals(query.ObjectName, StringComparison.OrdinalIgnoreCase)) return true;
        }
        return false;
    }

    private static bool ComponentMatches(GameObject gameObject, string component)
    {
        try
        {
            foreach (var value in gameObject.GetComponents<Component>())
            {
                if (value == null) continue;
                var type = value.GetActualType() ?? value.GetType();
                if (string.Equals(type.FullName, component, StringComparison.OrdinalIgnoreCase) ||
                    string.Equals(type.Name, component, StringComparison.OrdinalIgnoreCase))
                {
                    return true;
                }
            }
        }
        catch (Exception)
        {
        }
        return false;
    }

    private static void AppendSceneSummary(StringBuilder builder, Scene scene)
    {
        var roots = scene.GetRootGameObjects();
        var shown = Math.Min(roots.Length, MaxRootNames);
        builder.Append("{\"name\":\"").Append(Escape(scene.name)).Append('"');
        builder.Append(",\"path\":\"").Append(Escape(scene.path)).Append('"');
        builder.Append(",\"build_index\":").Append(scene.buildIndex);
        builder.Append(",\"is_loaded\":").Append(scene.isLoaded ? "true" : "false");
        builder.Append(",\"root_count\":").Append(roots.Length);
        builder.Append(",\"root_names\":[");
        for (var index = 0; index < shown; index++)
        {
            if (index > 0) builder.Append(',');
            builder.Append('"').Append(Escape(roots[index].name)).Append('"');
        }
        builder.Append("],\"root_names_shown\":").Append(shown);
        builder.Append(",\"root_names_truncated\":").Append(roots.Length > shown ? "true" : "false");
        builder.Append('}');
    }

    private static void AppendRootSummary(StringBuilder builder, GameObject gameObject)
    {
        builder.Append("{\"name\":\"").Append(Escape(gameObject.name)).Append('"');
        builder.Append(",\"path\":\"").Append(Escape(PathFor(gameObject.transform))).Append('"');
        builder.Append(",\"active_in_hierarchy\":").Append(gameObject.activeInHierarchy ? "true" : "false");
        builder.Append(",\"child_count\":").Append(gameObject.transform.childCount);
        var componentCount = 0;
        try
        {
            componentCount = gameObject.GetComponents<Component>().Length;
        }
        catch (Exception)
        {
        }
        builder.Append(",\"component_count\":").Append(componentCount);
        builder.Append('}');
    }

    private static void AppendObjectOrNull(StringBuilder builder, GameObject gameObject, GameSettings.SearchQuery query)
    {
        if (gameObject == null)
        {
            builder.Append("null");
            return;
        }
        builder.Append(Describe(gameObject, null, string.Empty, false, false, query));
    }

    private static string Describe(
        GameObject gameObject,
        GameObject matched,
        string childPath,
        bool childPathResolved,
        bool childPathMissing,
        GameSettings.SearchQuery query,
        string relativeTo = null)
    {
        var builder = new StringBuilder();
        builder.Append("{\"name\":\"").Append(Escape(gameObject.name)).Append('"');
        builder.Append(",\"path\":\"").Append(Escape(PathFor(gameObject.transform))).Append('"');
        if (!string.IsNullOrEmpty(relativeTo))
        {
            builder.Append(",\"child_path\":\"").Append(Escape(RelativePath(relativeTo, gameObject.transform))).Append('"');
        }
        builder.Append(",\"scene\":\"").Append(Escape(gameObject.scene.name)).Append('"');
        builder.Append(",\"tag\":\"").Append(Escape(SafeTag(gameObject))).Append('"');
        builder.Append(",\"layer\":").Append(gameObject.layer);
        builder.Append(",\"active_self\":").Append(gameObject.activeSelf ? "true" : "false");
        builder.Append(",\"active_in_hierarchy\":").Append(gameObject.activeInHierarchy ? "true" : "false");
        builder.Append(",\"components\":[");
        AppendComponents(builder, gameObject);
        builder.Append(']');
        AppendTransform(builder, gameObject.transform);
        if (matched != null && matched != gameObject)
        {
            builder.Append(",\"matched_path\":\"").Append(Escape(PathFor(matched.transform))).Append('"');
        }
        if (!string.IsNullOrEmpty(childPath))
        {
            builder.Append(",\"child_path\":\"").Append(Escape(childPath)).Append('"');
            builder.Append(",\"child_path_resolved\":").Append(childPathResolved ? "true" : "false");
            builder.Append(",\"child_path_missing\":").Append(childPathMissing ? "true" : "false");
        }
        if (query != null)
        {
            builder.Append(",\"query\":");
            AppendQuery(builder, query);
        }
        builder.Append('}');
        return builder.ToString();
    }

    private static void AppendSearch(StringBuilder builder, GameSettings.ObjectSearch search)
    {
        if (search == null)
        {
            builder.Append("null");
            return;
        }
        builder.Append("{\"include\":[");
        AppendQueries(builder, search.Include);
        builder.Append("],\"exclude\":[");
        AppendQueries(builder, search.Exclude);
        builder.Append("]}");
    }

    private static void AppendQueries(StringBuilder builder, GameSettings.SearchQuery[] queries)
    {
        if (queries == null) return;
        for (var index = 0; index < queries.Length; index++)
        {
            if (index > 0) builder.Append(',');
            AppendQuery(builder, queries[index] ?? new GameSettings.SearchQuery());
        }
    }

    private static void AppendQuery(StringBuilder builder, GameSettings.SearchQuery query)
    {
        builder.Append("{\"component\":\"").Append(Escape(query.Component ?? string.Empty)).Append('"');
        builder.Append(",\"tag\":\"").Append(Escape(query.Tag ?? string.Empty)).Append('"');
        builder.Append(",\"object_name\":\"").Append(Escape(query.ObjectName ?? string.Empty)).Append('"');
        builder.Append(",\"child_path\":\"").Append(Escape(query.ChildPath ?? string.Empty)).Append("\"}");
    }

    private static void AppendComponents(StringBuilder builder, GameObject gameObject)
    {
        try
        {
            var components = gameObject.GetComponents<Component>();
            var first = true;
            foreach (var component in components)
            {
                if (component == null) continue;
                if (!first) builder.Append(',');
                first = false;
                var type = component.GetActualType() ?? component.GetType();
                builder.Append('"').Append(Escape(type.FullName ?? type.Name)).Append('"');
            }
        }
        catch (Exception exception)
        {
            builder.Append("\"unreadable components: ").Append(Escape(exception.Message)).Append('"');
        }
    }

    private static void AppendTransform(StringBuilder builder, Transform transform)
    {
        builder.Append(",\"transform\":{\"position\":");
        AppendVector(builder, transform.position);
        builder.Append(",\"rotation\":");
        AppendQuaternion(builder, transform.rotation);
        builder.Append(",\"scale\":");
        AppendVector(builder, transform.localScale);
        builder.Append(",\"lossy_scale\":");
        AppendVector(builder, transform.lossyScale);
        builder.Append('}');
    }

    private static void AppendVector(StringBuilder builder, Vector3 value)
    {
        builder.Append('[').Append(Float(value.x)).Append(',').Append(Float(value.y)).Append(',').Append(Float(value.z)).Append(']');
    }

    private static void AppendQuaternion(StringBuilder builder, Quaternion value)
    {
        builder.Append('[').Append(Float(value.x)).Append(',').Append(Float(value.y)).Append(',')
            .Append(Float(value.z)).Append(',').Append(Float(value.w)).Append(']');
    }

    private static void AppendTransformText(StringBuilder builder, Transform transform, int depth)
    {
        var gameObject = transform.gameObject;
        builder.Append(' ', depth * 2);
        builder.Append(gameObject.name);
        var tag = SafeTag(gameObject);
        if (tag != "Untagged") builder.Append(" tag=").Append(tag);
        if (!gameObject.activeSelf) builder.Append(" inactive");
        builder.Append(" [");
        AppendComponentNames(builder, gameObject);
        builder.AppendLine("]");

        for (var index = 0; index < transform.childCount; index++)
        {
            AppendTransformText(builder, transform.GetChild(index), depth + 1);
        }
    }

    private static void AppendComponentNames(StringBuilder builder, GameObject gameObject)
    {
        try
        {
            var first = true;
            foreach (var component in gameObject.GetComponents<Component>())
            {
                if (component == null) continue;
                if (!first) builder.Append(", ");
                first = false;
                var type = component.GetActualType() ?? component.GetType();
                builder.Append(type.Name);
            }
        }
        catch (Exception exception)
        {
            builder.Append("unreadable components: ").Append(exception.Message);
        }
    }

    private static string SafeTag(GameObject gameObject)
    {
        try
        {
            return gameObject.tag;
        }
        catch (Exception)
        {
            return string.Empty;
        }
    }

    private static string PathFor(Transform transform)
    {
        var root = transform.root;
        var rootName = root != null && root.gameObject.scene.name != null && root.gameObject.scene.name.Length > 0
            ? root.gameObject.scene.name
            : DontDestroySceneName;
        return PathFor(transform, rootName);
    }

    private static string PathFor(Transform transform, string rootName)
    {
        var parts = new List<string>();
        var current = transform;
        while (current != null)
        {
            parts.Add(current.gameObject.name);
            current = current.parent;
        }
        parts.Reverse();
        return rootName + "/" + string.Join("/", parts.ToArray());
    }

    private static string Float(float value)
    {
        if (float.IsNaN(value) || float.IsInfinity(value)) return "0";
        return value.ToString("R", System.Globalization.CultureInfo.InvariantCulture);
    }

    private static string Error(Exception exception)
    {
        return "{\"engine\":\"unity\",\"error\":\"" + Escape(exception.ToString()) + "\"}";
    }

    private static string Escape(string value)
    {
        if (string.IsNullOrEmpty(value)) return string.Empty;
        var builder = new StringBuilder(value.Length + 8);
        foreach (var character in value)
        {
            switch (character)
            {
                case '"': builder.Append("\\\""); break;
                case '\\': builder.Append("\\\\"); break;
                case '\b': builder.Append("\\b"); break;
                case '\f': builder.Append("\\f"); break;
                case '\n': builder.Append("\\n"); break;
                case '\r': builder.Append("\\r"); break;
                case '\t': builder.Append("\\t"); break;
                default:
                    if (character < ' ')
                    {
                        builder.Append("\\u").Append(((int)character).ToString("x4"));
                    }
                    else
                    {
                        builder.Append(character);
                    }
                    break;
            }
        }
        return builder.ToString();
    }
}
