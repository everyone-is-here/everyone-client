using System.Collections.Generic;
using EveryoneClient.Extensions;
using EveryoneClient.Helpers;
using EveryoneClient.Native;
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
    private GameSettings _settings;
    private bool _usesOrigins;
    private bool _warnedMissingOrigins;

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
        _settings = settings;
        RefreshOrigins();
    }

    private bool HasOriginSearch => _settings?.Origin?.Include is { Length: > 0 };

    private void RefreshOrigins()
    {
        _originTransforms.Clear();
        _currentOrigin = null;
        CurrentOriginId = 0;

        if (HasOriginSearch)
        {
            var originObjects = ObjectFinder.FindObjects(_settings.Origin);
            if (originObjects != null)
            {
                foreach (var originObject in originObjects)
                {
                    if (originObject == null) continue;
                    _originTransforms[EveryoneNative.GetOriginId(originObject.transform.GetTransformPath())] =
                        originObject.transform;
                }
            }
        }

        _usesOrigins = _originTransforms.Count > 0;
        _originCheckTime = Time.realtimeSinceStartup;
        PushOrigins();

        if (_usesOrigins)
        {
            _warnedMissingOrigins = false;
        }
        else if (HasOriginSearch && !_warnedMissingOrigins)
        {
            _warnedMissingOrigins = true;
            EveryoneClientCore.LogWarning("Failed to find any origin points");
        }
    }

    private bool HasValidOriginTransforms()
    {
        foreach (var originTransform in _originTransforms.Values)
        {
            if (originTransform != null) return true;
        }

        return false;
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
            if (originTransform == null) continue;
            var distance = Vector3.Distance(originTransform.position, player.transform.position);
            if (closestOrigin == null || distance < currentDistance)
            {
                closestOrigin = originTransform;
                currentDistance = distance;
                closestOriginId = originEntry.Key;
            }
        }

        if (closestOrigin == null) return;

        _currentOrigin = closestOrigin;
        CurrentOriginId = closestOriginId;
    }

    private void Update()
    {
        if (!HasOriginSearch) return;
        if (Time.realtimeSinceStartup - _originCheckTime <= OriginCheckRateSeconds) return;

        _originCheckTime = Time.realtimeSinceStartup;

        // Origin objects can be part of a scene that gets unloaded and reloaded,
        // so look them up again if none of the cached ones are still alive.
        if (!HasValidOriginTransforms()) RefreshOrigins();

        if (_usesOrigins)
        {
            CheckForOrigin();
            PushOrigins();
        }
    }

    private void PushOrigins()
    {
        EveryoneNative.ClearOrigins();
        foreach (var entry in _originTransforms)
        {
            var originTransform = entry.Value;
            if (originTransform == null) continue;
            EveryoneNative.SetOriginTransform(entry.Key, originTransform.position, originTransform.rotation);
        }
    }
}