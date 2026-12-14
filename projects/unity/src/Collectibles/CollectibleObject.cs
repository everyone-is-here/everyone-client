using System;
using System.Collections.Generic;
using EveryoneClient.Extensions;
using EveryoneClient.Settings;
using UnityEngine;
using Vector3 = UnityEngine.Vector3;

namespace EveryoneClient.Collectibles;

public class CollectibleObject : MonoBehaviour
{
  public static readonly Dictionary<int, CollectibleObject> All = new();

  private int _id;
  private EveryoneMesh[] _meshes;

#if CPP
    public CollectibleObject(IntPtr ptr) : base(ptr) { }
#endif

  public static CollectibleObject Create(int id)
  {
    var instance = new GameObject().AddComponentSafe<CollectibleObject>();
    instance.name = $"EveryoneCollectible-{id}";
    instance._id = id;
    All[id] = instance;

    return instance;
  }

  private void Start()
  {
    _meshes = ShapeCatalog.Build(transform, ShapeType.Collectible);
    foreach (var mesh in _meshes)
    {
      if (mesh != null) mesh.SetColors(Color.white, Color.black);
    }
    GameSettingsManager.OnSettings += OnSettings;
  }

  private void OnDestroy()
  {
    All.Remove(_id);
    GameSettingsManager.OnSettings -= OnSettings;
  }

  private void OnSettings(GameSettings settings)
  {
    transform.localScale = Vector3.one * settings.UnitsPerMeter;
  }

  private void Update()
  {
    transform.Rotate(Vector3.up, 50f * Time.deltaTime);
    transform.Rotate(Vector3.right, 30f * Time.deltaTime);
  }

  public void ApplyFrame(Vector3 position, int origin)
  {
    var originTransform = OriginManager.Instance.GetOriginTransform(origin);
    if (transform.parent != originTransform)
    {
      transform.parent = originTransform;
    }

    transform.localPosition = position;
  }
}
