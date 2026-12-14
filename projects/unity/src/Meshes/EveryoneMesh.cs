using UnityEngine;
using EveryoneClient.Extensions;
using System;
using EveryoneClient.Helpers;
using EveryoneClient.Settings;

#if CPP
using EveryoneClient.UniverseLib.Runtime.Il2Cpp;
#endif

namespace EveryoneClient;

public class EveryoneMesh : MonoBehaviour
{

#if CPP
    public EveryoneMesh(IntPtr ptr) : base(ptr) { }
#endif

  public enum MaterialVariant
  {
    Primary,
    Secondary,
  }

  private MeshFilter _meshFilter;
  private MeshRenderer _renderer;
  private MaterialVariant _materialVariant;
  private GameSettings _settings;
  private Color _primaryColor = Color.white;
  private Color _secondaryColor = Color.black;
  private bool _hasColors;

  public static EveryoneMesh Create(Transform parent, MaterialVariant materialVariant)
  {
    var gameObject = new GameObject
    {
      name = nameof(EveryoneMesh)
    };
    gameObject.transform.parent = parent;
    gameObject.transform.localPosition = Vector3.zero;
    gameObject.transform.localRotation = Quaternion.identity;
    gameObject.transform.localScale = Vector3.one;

    var instance = gameObject.AddComponentSafe<EveryoneMesh>();
    instance._materialVariant = materialVariant;
    instance._meshFilter = gameObject.AddComponentSafe<MeshFilter>();
    instance._renderer = gameObject.AddComponentSafe<MeshRenderer>();
    return instance;
  }

  private void Start()
  {
    GameSettingsManager.OnSettings += OnSettings;
  }

  public void SetMesh(Mesh mesh)
  {
    _meshFilter.sharedMesh = mesh;
  }

  private void OnDestroy()
  {
    GameSettingsManager.OnSettings -= OnSettings;
  }

  public void SetColors(Color primary, Color secondary)
  {
    _hasColors = true;
    _primaryColor = primary;
    _secondaryColor = secondary;
    RefreshMaterial();
  }

  private void OnSettings(GameSettings settings)
  {
    _settings = settings;
    RefreshMaterial();
    gameObject.layer = Mathf.Clamp(settings.Rendering.Layer, 0, 31);
    try
    {
      _renderer.sortingOrder = Mathf.Clamp(settings.Rendering.SortOrder, short.MinValue, short.MaxValue);
    }
    catch (Exception)
    {
    }
  }

  private void RefreshMaterial()
  {
    if (_renderer == null || !_hasColors) return;
    var settings = _settings ?? GameSettingsManager.Current;
    var color = _materialVariant == MaterialVariant.Primary ? _primaryColor : _secondaryColor;
    _renderer.material = ShaderHelper.GetMaterial(settings, _materialVariant, color);
  }

  public static Mesh MakeMesh(string meshName, Vector3[] vertices, int[] triangles, Vector2[] uvs = null)
  {
    var mesh = new Mesh
    {
      name = meshName,
      vertices = vertices,
      triangles = triangles,
    };

    if (uvs is { Length: > 0 })
    {
      mesh.uv = uvs;
    }

    mesh.RecalculateNormals();
    mesh.RecalculateBounds();
    mesh.hideFlags |= HideFlags.DontUnloadUnusedAsset | HideFlags.DontSaveInEditor | HideFlags.DontSaveInBuild;
    return mesh;
  }
}