using System;
using EveryoneClient.Extensions;
using EveryoneClient.Helpers;
using EveryoneClient.Settings;
using UnityEngine;
using EveryoneClient.UniverseLib;
using EveryoneClient.UniverseLib.Utility;
using Quaternion = UnityEngine.Quaternion;
using Vector3 = UnityEngine.Vector3;
using EveryoneClient.DataTypes;

namespace EveryoneClient.Players;

public class RemotePlayer : EveryonePlayer
{
    private const float MinDistanceToLocalPlayerBase = 0.3f;

    private int _id;
    private GameObject _model;
    private EveryoneMesh[] _meshes;
    private Transform _scaleSignsWrapper;
    private float _minDistanceToLocalPlayer;
    private Color _primaryColor = Color.white;
    private Color _secondaryColor = Color.black;

#if CPP
    public RemotePlayer(IntPtr ptr) : base(ptr) { }
#endif

    public static RemotePlayer Create(int id)
    {
        EveryoneClientCore.Log($"Creating remote player {id}");

        var playerInstance = new GameObject().AddComponentSafe<RemotePlayer>();
        playerInstance.name = $"RemotePlayer${id.ToString()}";
        playerInstance._id = id;

        return playerInstance;
    }

    private void Start()
    {
        EveryoneClientCore.Log($"Remote player {_id} created");

        _scaleSignsWrapper = new GameObject().transform;
        _scaleSignsWrapper.name = $"PlayerScaleWrapper_{_id}";
        _scaleSignsWrapper.parent = transform;
        _scaleSignsWrapper.localPosition = Vector3.zero;
        _scaleSignsWrapper.localRotation = Quaternion.identity;

        _model = new GameObject
        {
            name = $"PlayerModel_{_id}"
        };
        _model.transform.parent = _scaleSignsWrapper;
        _model.transform.localPosition = Vector3.zero;
        _model.transform.localRotation = Quaternion.identity;

        _meshes = ShapeCatalog.Build(_model.transform, ShapeType.Player);
        ApplyColors(_primaryColor, _secondaryColor);

        GameSettingsManager.OnSettings += OnSettings;
    }

    protected override void OnDestroy()
    {
        base.OnDestroy();
        EveryoneClientCore.Log($"Remote player {_id} destroyed");
        PlayerManager.RemotePlayers.Remove(_id);
        GameSettingsManager.OnSettings -= OnSettings;
    }

    private void OnSettings(GameSettings settings)
    {
        _model.transform.localScale = Vector3.one * settings.UnitsPerMeter;
        _minDistanceToLocalPlayer = MinDistanceToLocalPlayerBase * settings.UnitsPerMeter;
    }

    protected override void ApplyColors(Color primary, Color secondary)
    {
        _primaryColor = primary;
        _secondaryColor = secondary;
        if (_meshes == null) return;
        foreach (var mesh in _meshes)
        {
            if (mesh != null) mesh.SetColors(primary, secondary);
        }
    }

    private void LateUpdate()
    {
        UpdateVisibility();
    }

    public void UpdateTransform(Bool3 scaleSigns, int origin)
    {
        var nextParent = origin == 0 ? null : OriginManager.Instance.GetOriginTransform(origin);
        if (nextParent != transform.parent)
        {
            transform.parent = nextParent;
        }

        if (_scaleSignsWrapper != null)
        {
            _scaleSignsWrapper.localScale = scaleSigns.ToUnity();
        }
    }

    public void ApplyFrame(Vector3 position, Quaternion rotation, int petCount, float[] petPositions, float[] petRotations)
    {
        transform.localPosition = position;
        transform.localRotation = rotation;
        ApplyPets(petCount, petPositions, petRotations);
    }

    private void UpdateVisibility()
    {
        if (EveryoneClientBehaviour.MainCamera.IsNullOrDestroyed()) return;

        _model.SetActive(
            Vector3.Distance(EveryoneClientBehaviour.MainCamera.transform.position, transform.position) >= _minDistanceToLocalPlayer);
    }
}
