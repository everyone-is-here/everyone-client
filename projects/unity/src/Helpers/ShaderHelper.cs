using System.Collections;
using EveryoneClient.Extensions;
using EveryoneClient.Settings;
using UnityEngine;
using EveryoneClient.UniverseLib;
using Mono.CSharp;
using System;
using EveryoneClient.UniverseLib.Runtime;

#if CPP
using EveryoneClient.UniverseLib.Reflection;
#endif

namespace EveryoneClient.Helpers;

public static class ShaderHelper
{
    private static Shader _shader;
    private static Material _primaryMaterial;
    private static Material _secondaryMaterial;

    private static readonly string[] ShaderNames =
    [
        "Hidden/Internal-Colored",
        "Unlit",
        "HDRP/Unlit",
        "Universal Render Pipeline/Unlit",
        "Unlit/Color",
        "Unlit/Texture",
        "Lightweight Render Pipeline/Unlit",
        "Mobile/Unlit (Supports Lightmap)",
        "Standard",
        "HDRP/Lit",
        "Universal Render Pipeline/Simple Lit",
        "Universal Render Pipeline/Lit",
        "Lightweight Render Pipeline/Simple Lit",
        "Lightweight Render Pipeline/Lit",
        "Mobile/VertexLit",
        "Mobile/Diffuse",
        "Legacy Shaders/Diffuse",
        "Legacy Shaders/VertexLit",
        "Diffuse",
        "VertexLit",
        "Standard (Specular setup)"
    ];

    private static Shader FindShader(GameSettings settings)
    {
        if (_shader == null)
        {
            if (!settings.Rendering.ShaderName.IsNullOrWhiteSpace())
            {
                _shader = Shader.Find(settings.Rendering.ShaderName);
            }

            if (_shader == null)
            {
                foreach (var shaderName in ShaderNames)
                {
                    var shader = Shader.Find(shaderName);
                    if (shader != null)
                    {
                        EveryoneClientCore.Log($"Found shader: {shaderName}");
                        _shader = shader;
                        break;
                    }
                }
            }

            if (_shader == null)
            {
                EveryoneClientCore.LogError("Failed to find a default shader. Everyone's visuals might look very broken.");
            }
        }

        return _shader;
    }

    public static Material GetPrimaryMaterial(GameSettings settings)
    {
        if (_primaryMaterial == null)
        {
            _primaryMaterial = new Material(FindShader(settings))
            {
                color = Color.white,
                mainTexture = CreateSolidColorTexture(Color.white),
                renderQueue = settings.Rendering.RenderQueue
            };
            _primaryMaterial.hideFlags |= HideFlags.DontUnloadUnusedAsset;
        }
        return _primaryMaterial;
    }

    public static Material GetSecondaryMaterial(GameSettings settings)
    {
        if (_secondaryMaterial == null)
        {
            _secondaryMaterial = new Material(FindShader(settings))
            {
                color = Color.black,
                mainTexture = CreateSolidColorTexture(Color.black),
                renderQueue = settings.Rendering.RenderQueue
            };
            _secondaryMaterial.hideFlags |= HideFlags.DontUnloadUnusedAsset;
        }
        return _secondaryMaterial;
    }

    private static Texture2D CreateSolidColorTexture(Color color)
    {
        try
        {
            Texture2D tex = TextureHelper.NewTexture2D(1, 1);
            tex.SetPixel(0, 0, color);
            tex.Apply();
            tex.hideFlags |= HideFlags.DontUnloadUnusedAsset;
            return tex;
        }
        catch (Exception ex)
        {
            EveryoneClientCore.LogWarning($"Failed to create solid color texture: {ex}");
            return null;
        }
    }
}