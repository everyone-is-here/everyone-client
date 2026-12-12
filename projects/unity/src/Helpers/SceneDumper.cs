using System;
using System.Collections.Generic;
using System.Text;
using EveryoneClient.Native;
using EveryoneClient.UniverseLib;
using UnityEngine;

namespace EveryoneClient.Helpers;

public static class SceneDumper
{
    private const string FallbackSceneName = "scene";

    public static void Dump()
    {
        var sceneName = UnityHelper.GetSceneName();
        if (string.IsNullOrEmpty(sceneName))
        {
            sceneName = FallbackSceneName;
        }

        try
        {
            var roots = GatherRoots();
            var text = DumpSceneText(sceneName, roots);
            EveryoneNative.SubmitSceneDump(sceneName, text);
        }
        catch (Exception exception)
        {
            EveryoneNative.SubmitSceneDump(sceneName, "Scene dump failed:\n" + exception);
        }
    }

    private static List<GameObject> GatherRoots()
    {
        var roots = new List<GameObject>();
        var seen = new HashSet<int>();

        foreach (var candidate in RuntimeHelper.FindObjectsOfTypeAll(typeof(GameObject)))
        {
            var gameObject = candidate as GameObject;
            if (gameObject == null || gameObject.transform.parent != null)
            {
                continue;
            }
            if (seen.Add(gameObject.GetInstanceID()))
            {
                roots.Add(gameObject);
            }
        }

        return roots;
    }

    private static string DumpSceneText(string sceneName, List<GameObject> roots)
    {
        var builder = new StringBuilder();
        builder.Append("Scene: ").Append(sceneName).AppendLine();
        builder.Append("Engine: Unity ").Append(Application.unityVersion).AppendLine();
        builder.AppendLine();

        foreach (var root in roots)
        {
            AppendTransform(builder, root.transform, 0);
        }

        return builder.ToString();
    }

    private static void AppendTransform(StringBuilder builder, Transform transform, int depth)
    {
        var gameObject = transform.gameObject;

        builder.Append(' ', depth * 2);
        builder.Append(gameObject.name);
        var tag = SafeTag(gameObject);
        if (tag != "Untagged")
        {
            builder.Append(" tag=").Append(tag);
        }
        if (!gameObject.activeSelf)
        {
            builder.Append(" inactive");
        }
        builder.Append(" [");
        AppendComponents(builder, gameObject);
        builder.AppendLine("]");

        for (var index = 0; index < transform.childCount; index++)
        {
            AppendTransform(builder, transform.GetChild(index), depth + 1);
        }
    }

    private static void AppendComponents(StringBuilder builder, GameObject gameObject)
    {
        var first = true;

        try
        {
            foreach (var component in gameObject.GetComponents<Component>())
            {
                if (component == null)
                {
                    continue;
                }

                if (!first)
                {
                    builder.Append(", ");
                }

                first = false;
                var type = component.GetActualType() ?? component.GetType();
                builder.Append(type.Name);
            }
        }
        catch (Exception exception)
        {
            if (!first)
            {
                builder.Append(", ");
            }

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
}
