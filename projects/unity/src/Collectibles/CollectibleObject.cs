using EveryoneClient.Extensions;
using EveryoneClient.Settings;
using UnityEngine;
using Vector3 = UnityEngine.Vector3;
using EveryoneClient.Generated;
using System;

namespace EveryoneClient.Collectibles;

public class CollectibleObject : MonoBehaviour
{
  private CollectibleNearbyPayload _payload;

#if CPP
    public CollectibleObject(IntPtr ptr) : base(ptr) { }
#endif

  public static CollectibleObject Create(CollectibleNearbyPayload payload)
  {
    var instance = new GameObject().AddComponentSafe<CollectibleObject>();
    instance.name = $"EveryoneCollectible-{payload.CollectibleId}";
    instance._payload = payload;

    return instance;
  }

  private void Start()
  {
    gameObject.transform.parent = OriginManager.Instance.GetOriginTransform(_payload.Origin);
    gameObject.transform.localPosition = _payload.Position.ToUnity();

    ShapeCatalog.Build(transform, ShapeType.Collectible);

    GameSettingsManager.OnSettings += OnSettings;
  }

  private void Update()
  {
    transform.Rotate(Vector3.up, 50f * Time.deltaTime);
    transform.Rotate(Vector3.right, 30f * Time.deltaTime);
  }

  private void OnDestroy()
  {
    GameSettingsManager.OnSettings -= OnSettings;
  }

  private void OnSettings(GameSettings settings)
  {
    transform.localScale = Vector3.one * settings.BaseScale;
  }
}