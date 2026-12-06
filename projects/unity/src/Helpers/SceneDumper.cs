using System;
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

        builder.Append(' ', depth * 2);
        builder.Append(gameObject.name);
        if (gameObject.tag != "Untagged")
        {
            builder.Append(" tag=").Append(gameObject.tag);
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
}
