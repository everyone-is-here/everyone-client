using System.Collections;
using System.Collections.Generic;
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
    private static string _shaderName;
    private static readonly Dictionary<int, Material> Materials = new();
    private static readonly Dictionary<int, Texture2D> Textures = new();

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
        var requestedShader = settings.Rendering.ShaderName ?? "";
        if (_shader == null || _shaderName != requestedShader)
        {
            _shader = null;
            _shaderName = requestedShader;
            if (!requestedShader.IsNullOrWhiteSpace())
            {
                _shader = Shader.Find(requestedShader);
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

    private static int ColorKey(Color color)
    {
        int r = Mathf.RoundToInt(Mathf.Clamp01(color.r) * 255f);
        int g = Mathf.RoundToInt(Mathf.Clamp01(color.g) * 255f);
        int b = Mathf.RoundToInt(Mathf.Clamp01(color.b) * 255f);
        return (r << 16) | (g << 8) | b;
    }

    public static Material GetMaterial(GameSettings settings, EveryoneMesh.MaterialVariant variant, Color color)
    {
        int colorKey = ColorKey(color);
        int key = (variant == EveryoneMesh.MaterialVariant.Primary ? 0 : 1 << 24) | colorKey;
        if (!Materials.TryGetValue(key, out var material) || material == null)
        {
            material = new Material(FindShader(settings));
            material.hideFlags |= HideFlags.DontUnloadUnusedAsset;
            Materials[key] = material;
        }

        var shader = FindShader(settings);
        if (shader != null && material.shader != shader)
        {
            material.shader = shader;
        }

        if (!Textures.TryGetValue(colorKey, out var texture) || texture == null)
        {
            texture = CreateSolidColorTexture(color);
            if (texture != null)
            {
                Textures[colorKey] = texture;
            }
        }

        material.color = color;
        if (material.HasProperty("_Color")) material.SetColor("_Color", color);
        if (material.HasProperty("_BaseColor")) material.SetColor("_BaseColor", color);
        if (texture != null)
        {
            material.mainTexture = texture;
            if (material.HasProperty("_MainTex")) material.SetTexture("_MainTex", texture);
            if (material.HasProperty("_BaseMap")) material.SetTexture("_BaseMap", texture);
        }
        material.renderQueue = settings.Rendering.RenderQueue;
        return material;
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
