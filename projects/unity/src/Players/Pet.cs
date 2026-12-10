using System;
using EveryoneClient.Extensions;
using EveryoneClient.Settings;
using UnityEngine;
using EveryoneClient.UniverseLib;
using EveryoneClient.UniverseLib.Utility;

namespace EveryoneClient.Players;

public class Pet : MonoBehaviour
{
    private const float MinDistanceToCamera = 0.3f;

    private EveryonePlayer _owner;
    private GameObject _model;
    private float _minDistanceToCamera = MinDistanceToCamera;

#if CPP
    public Pet(IntPtr ptr) : base(ptr) { }
#endif

    public static Pet Create(EveryonePlayer player)
    {
        var instanceObject = new GameObject
        {
            name = $"PetOf{player.name}"
        };

        var instance = instanceObject.AddComponentSafe<Pet>();
        instance.name = "Pet";
        instance._owner = player;

        return instance;
    }

    private void Start()
    {
        transform.position = _owner.transform.position;

        var model = new GameObject
        {
            name = "PetModel"
        };
        model.transform.parent = transform;
        model.transform.localPosition = Vector3.zero;
        model.transform.localRotation = Quaternion.identity;
        model.transform.localScale = Vector3.one;

        ShapeCatalog.Build(model.transform, ShapeType.Pet);
        _model = model;
    }

    private void OnEnable()
    {
        GameSettingsManager.OnSettings += OnSettings;
    }

    private void OnDisable()
    {
        GameSettingsManager.OnSettings -= OnSettings;
    }

    private void OnSettings(GameSettings settings)
    {
        transform.localScale = Vector3.one * settings.UnitsPerMeter;
        _minDistanceToCamera = MinDistanceToCamera * settings.UnitsPerMeter;
    }

    public void ApplyTransform(Vector3 position, Quaternion rotation)
    {
        transform.position = position;
        transform.rotation = rotation;
    }

    private void LateUpdate()
    {
        if (_owner.IsNullOrDestroyed())
        {
            Destroy(gameObject);
            return;
        }

        if (!_model.IsNullOrDestroyed() && !EveryoneClientBehaviour.MainCamera.IsNullOrDestroyed())
        {
            _model.SetActive(
                Vector3.Distance(EveryoneClientBehaviour.MainCamera.transform.position, transform.position) >= _minDistanceToCamera);
        }
    }
}
