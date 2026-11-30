using System.Collections.Generic;
using EveryoneClient.Extensions;
using EveryoneClient.Helpers;
using EveryoneClient.Players;
using EveryoneClient.Settings;
using UnityEngine;
using EveryoneClient.UniverseLib.Utility;
using Debug = UnityEngine.Debug;
using System;


#if CPP
using EveryoneClient.UniverseLib.Reflection;
#endif

namespace EveryoneClient;

// Lets games with a floating origin sync players by their position relative to
// world objects instead of world position.
public class OriginManager : MonoBehaviour
{
#if CPP
    public OriginManager(IntPtr ptr) : base(ptr) { }
#endif

    public int CurrentOriginId { get; private set; }
    public static OriginManager Instance { get; private set; }

    private const float OriginCheckRateSeconds = 3f;
    private readonly Dictionary<int, Transform> _originTransforms = [];
    private float _originCheckTime;
    private Transform _currentOrigin;
    private bool _usesOrigins;

    public static void Create()
    {
        if (!Instance.IsNullOrDestroyed())
        {
            Destroy(Instance.gameObject);
        }

        Instance = new GameObject().AddComponentSafe<OriginManager>();
        Instance.name = nameof(OriginManager);
    }

    private void Start()
    {
        GameSettingsManager.OnSettings += OnSettings;
    }

    private void OnDestroy()
    {
        GameSettingsManager.OnSettings -= OnSettings;
        Create();
    }

    private void OnSettings(GameSettings settings)
    {
        var originObjects = ObjectFinder.FindObjects(settings.Origin);
        if (originObjects == null)
        {
            _usesOrigins = false;
            return;
        }

        _usesOrigins = true;
        _originTransforms.Clear();
        foreach (var originObject in originObjects)
        {
            _originTransforms[originObject.transform.GetTransformPath().GetDeterministicHashCode()] = originObject.transform;
        }

        _originCheckTime = Time.realtimeSinceStartup;
    }

    public Vector3 GetLocalPosition(Vector3 worldPosition)
    {
        return _currentOrigin == null ? worldPosition : _currentOrigin.InverseTransformPoint(worldPosition);
    }

    public Quaternion GetLocalRotation(Quaternion worlRotation)
    {
        return _currentOrigin == null ? worlRotation : Quaternion.Inverse(_currentOrigin.rotation) * worlRotation;
    }

    public Transform GetOriginTransform(int originHash)
    {
        var success = _originTransforms.TryGetValue(originHash, out var originTransform);
        return success ? originTransform : null;
    }

    private void CheckForOrigin()
    {
        var player = LocalPlayer.Instance;

        if (player == null) return;

        Transform closestOrigin = null;
        var currentDistance = 0f;
        var closestOriginId = 0;
        foreach (var originEntry in _originTransforms)
        {
            var originTransform = originEntry.Value;
            var distance = Vector3.Distance(originTransform.position, player.transform.position);
            if (closestOrigin == null || distance < currentDistance)
            {
                closestOrigin = originTransform;
                currentDistance = distance;
                closestOriginId = originEntry.Key;
            }
        }

        if (closestOrigin == null)
        {
            EveryoneClientCore.LogWarning("Failed to find any origin points");
            return;
        }

        _currentOrigin = closestOrigin;
        CurrentOriginId = closestOriginId;
    }

    private void Update()
    {
        if (_usesOrigins && Time.realtimeSinceStartup - _originCheckTime > OriginCheckRateSeconds)
        {
            CheckForOrigin();
            _originCheckTime = Time.realtimeSinceStartup;
        }
    }
}