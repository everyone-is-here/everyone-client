using System;
using System.Collections.Generic;
using System.Text;
using EveryoneClient.Native;
using UnityEngine;
using UnityEngine.SceneManagement;

namespace EveryoneClient.Helpers;

public static class SceneDumper
{
    public static void Dump()
    {
        var builder = new StringBuilder();

        try
        {
            var scene = SceneManager.GetActiveScene();
            builder.Append("Scene: ").Append(scene.name).Append(" path=").AppendLine(scene.path);
            foreach (var root in scene.GetRootGameObjects())
            {
                AppendTransform(builder, root.transform, 0);
            }
        }
        catch (Exception exception)
        {
            builder.Append("Failed to dump scene: ").AppendLine(exception.ToString());
        }

        var text = builder.ToString();
        var copied = false;

        try
        {
            GUIUtility.systemCopyBuffer = text;
            copied = GUIUtility.systemCopyBuffer == text;
        }
        catch (Exception)
        {
        }

        EveryoneNative.SubmitSceneDump(text, copied);
    }

    private static void AppendTransform(StringBuilder builder, Transform transform, int depth)
    {
        var gameObject = transform.gameObject;
        var position = transform.position;

        builder.Append(' ', depth * 2);
        builder.Append(gameObject.name);
        builder.Append(" path=").Append(GetPath(transform));
        builder.Append(" tag=").Append(gameObject.tag);
        builder.Append(" layer=").Append(LayerName(gameObject.layer));
        builder.Append(" active=").Append(gameObject.activeSelf);
        builder.Append(" position=(")
            .Append(position.x.ToString("F2")).Append(',')
            .Append(position.y.ToString("F2")).Append(',')
            .Append(position.z.ToString("F2")).Append(')');
        builder.Append(" components=[");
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
                builder.Append(component.GetType().Name);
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

    private static string GetPath(Transform transform)
    {
        var parts = new List<string>();

        while (transform != null)
        {
            parts.Add(transform.name);
            transform = transform.parent;
        }

        parts.Reverse();
        return string.Join("/", parts.ToArray());
    }

    private static string LayerName(int layer)
    {
        var name = LayerMask.LayerToName(layer);
        return string.IsNullOrEmpty(name) ? layer.ToString() : name;
    }
}
