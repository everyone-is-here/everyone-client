using UnityEngine;
using Debug = UnityEngine.Debug;
using System.Collections.Generic;
using EveryoneClient.Extensions;
using EveryoneClient.Helpers;
using EveryoneClient.Notes;
using EveryoneClient.Collectibles;
using EveryoneClient.Players;
using EveryoneClient.Settings;
using EveryoneClient.Native;
using System;
using EveryoneClient.UniverseLib;
using EveryoneClient.UniverseLib.Utility;
using System.Reflection;

#if CPP
using EveryoneClient.UniverseLib.Reflection;
using Il2CppInterop.Runtime.Injection;
#endif


namespace EveryoneClient
{
  public class EveryoneClientBehaviour : MonoBehaviour
  {
    private static EveryoneClientBehaviour Instance;

    private const float PlayerObjectCheckRateSeconds = 1f;
    private const float LocalStateSendIntervalSeconds = 0.05f;
    private const int MaxFramePlayers = 64;
    private const int MaxFrameCollectibles = 64;

    private static readonly EveryoneNative.RenderPlayer[] FramePlayers = new EveryoneNative.RenderPlayer[MaxFramePlayers];
    private static readonly EveryoneNative.RenderCollectible[] FrameCollectibles = new EveryoneNative.RenderCollectible[MaxFrameCollectibles];
    private static readonly HashSet<int> FramePlayerIds = new();
    private static readonly HashSet<int> FrameCollectibleIds = new();
    private static readonly List<int> StalePlayers = new();
    private static readonly List<int> StaleCollectibles = new();

    private static GameObject _previousLocalPlayerObject;
    private static GameObject _audioListenerObject;
    private static Camera _fallbackCamera;
    private static int _lastScene = int.MinValue;
    private static bool _nativeStarted;
    private static Renderer _viewportRenderer;
    private static Camera _viewportDisplayCamera;
    private static RenderTexture _viewportTexture;
    private static int _viewportScreenWidth;
    private static int _viewportScreenHeight;
    private static int _loggedViewportScreenWidth;
    private static int _loggedViewportScreenHeight;
    private static bool _loggedViewportFullScreen;
    private static RenderTexture _loggedViewportTexture;

    public static Camera MainCamera { get; private set; }

    private static GameSettings _gameSettings = new();
    private float _playerObjectCheckTime;
    private float _localStateSendTime;

#if CPP
    public EveryoneClientBehaviour(IntPtr ptr) : base(ptr)
    {
    }
#endif

    internal static void Create()
    {
#if CPP
      ClassInjector.RegisterTypeInIl2Cpp<EveryoneClientBehaviour>();
      ClassInjector.RegisterTypeInIl2Cpp<LocalPlayer>();
      ClassInjector.RegisterTypeInIl2Cpp<RemotePlayer>();
      ClassInjector.RegisterTypeInIl2Cpp<NoteObject>();
      ClassInjector.RegisterTypeInIl2Cpp<CollectibleObject>();
      ClassInjector.RegisterTypeInIl2Cpp<NoteManager>();
      ClassInjector.RegisterTypeInIl2Cpp<LookAtCamera>();
      ClassInjector.RegisterTypeInIl2Cpp<OriginManager>();
      ClassInjector.RegisterTypeInIl2Cpp<Pet>();
      ClassInjector.RegisterTypeInIl2Cpp<EveryoneMesh>();
#endif

      var instance = new GameObject
      {
        name = "NetworkManager"
      };
      DontDestroyOnLoad(instance);
      instance.hideFlags = HideFlags.HideAndDontSave;
      Instance = instance.AddComponentSafe<EveryoneClientBehaviour>();

      NoteManager.Create();
      OriginManager.Create();
    }

    private void Awake()
    {
      // Update even if window isn't focused, otherwise we don't receive.
      Application.runInBackground = true;

      try
      {
        StartNative();
      }
      catch (Exception exception)
      {
        EveryoneClientCore.LogError($"Failed to start everyone-library. {exception}");
      }

      GameSettingsManager.OnSettings += OnSettings;
    }

    private static void OnSettings(GameSettings settings)
    {
      _gameSettings = settings;
      ObjectFinder.ClearCache();
    }

    private static void StartNative()
    {
      if (_nativeStarted) return;

      _nativeStarted = EveryoneNative.Start(null);
      if (!_nativeStarted)
      {
        EveryoneClientCore.LogError("everyone-library failed to load; networking is disabled.");
        return;
      }

      GameSettingsManager.Load();
    }

    private void OnEnable()
    {
      _playerObjectCheckTime = Time.realtimeSinceStartup;
    }

    private static void CheckForPlayerObject()
    {
      MainCamera = GetCamera();
      var currentLocalPlayerObject = GetLocalPlayerObject();

      if (currentLocalPlayerObject == null || currentLocalPlayerObject == _previousLocalPlayerObject) return;

      LocalPlayer.Create(currentLocalPlayerObject);
      _previousLocalPlayerObject = currentLocalPlayerObject;
    }

    private static GameObject GetAudioListenerObject()
    {
      if (!UnityHelper.TypeExists("UnityEngine.AudioListener", true)) return null;

      var cachedAudioListener = _audioListenerObject == null ? null : _audioListenerObject.GetComponentSafe<AudioListener>();
      if (cachedAudioListener != null && cachedAudioListener.enabled && _audioListenerObject.activeInHierarchy)
      {
        return _audioListenerObject;
      }

      var audioListener = UnityHelper.FindObjectOfType<AudioListener>();
      _audioListenerObject = audioListener == null ? null : audioListener.gameObject;
      return _audioListenerObject;
    }

    private static Camera GetCamera()
    {
      if (_gameSettings == null) return null;

      var cameraObjectFromConfig = ObjectFinder.FindObject(_gameSettings.MainCamera);
      if (cameraObjectFromConfig != null) return cameraObjectFromConfig.GetComponentSafe<Camera>();

      var audioListenerCamera = GetAudioListenerObject()?.GetComponentSafe<Camera>();
      if (audioListenerCamera != null) return audioListenerCamera;

      var mainCamera = Camera.main;
      if (mainCamera != null) return mainCamera;

      if (Camera.current != null) return Camera.current;

      if (_fallbackCamera != null && _fallbackCamera.enabled && _fallbackCamera.gameObject.activeInHierarchy)
        return _fallbackCamera;

      _fallbackCamera = UnityHelper.FindObjectOfType<Camera>();
      return _fallbackCamera;
    }

    private static GameObject GetLocalPlayerObject()
    {
      if (_gameSettings == null) return null;

      var playerFromConfig = ObjectFinder.FindObject(_gameSettings.LocalPlayer);
      if (playerFromConfig != null)
      {
        return playerFromConfig;
      }

      var audioListener = GetAudioListenerObject();
      if (audioListener != null) return audioListener.gameObject;

      if (MainCamera != null) return MainCamera.gameObject;

      EveryoneClientCore.Log("Failed to find any useful object for the player.");
      return null;
    }

    private static void SyncRenderFrame()
    {
      EveryoneNative.RenderFrame(out var local, FramePlayers, out var playerCount, FrameCollectibles, out var collectibleCount);

      FrameCollectibleIds.Clear();
      for (var i = 0; i < collectibleCount; i++)
      {
        var collectible = FrameCollectibles[i];
        FrameCollectibleIds.Add(collectible.Id);

        if (!CollectibleObject.All.TryGetValue(collectible.Id, out var instance) || instance.IsNullOrDestroyed())
        {
          instance = CollectibleObject.Create(collectible.Id);
        }

        instance.ApplyFrame(
          new Vector3(collectible.Position[0], collectible.Position[1], collectible.Position[2]),
          collectible.Origin);
      }

      StaleCollectibles.Clear();
      foreach (var collectibleId in CollectibleObject.All.Keys)
      {
        if (!FrameCollectibleIds.Contains(collectibleId))
        {
          StaleCollectibles.Add(collectibleId);
        }
      }
      foreach (var collectibleId in StaleCollectibles)
      {
        if (CollectibleObject.All.TryGetValue(collectibleId, out var instance) && !instance.IsNullOrDestroyed())
        {
          UnityEngine.Object.Destroy(instance.gameObject);
        }
      }

      FramePlayerIds.Clear();
      for (var i = 0; i < playerCount; i++)
      {
        var player = FramePlayers[i];
        FramePlayerIds.Add(player.Id);

        if (!PlayerManager.RemotePlayers.TryGetValue(player.Id, out var remote) || remote.IsNullOrDestroyed())
        {
          continue;
        }

        remote.ApplyFrame(
          new Vector3(player.Position[0], player.Position[1], player.Position[2]),
          new Quaternion(player.Rotation[0], player.Rotation[1], player.Rotation[2], player.Rotation[3]),
          player.PetCount,
          player.PetPositions,
          player.PetRotations);
        remote.SetColors(
          new Color(player.PrimaryColor[0], player.PrimaryColor[1], player.PrimaryColor[2], 1f),
          new Color(player.SecondaryColor[0], player.SecondaryColor[1], player.SecondaryColor[2], 1f));
      }

      StalePlayers.Clear();
      foreach (var playerId in PlayerManager.RemotePlayers.Keys)
      {
        if (!FramePlayerIds.Contains(playerId))
        {
          StalePlayers.Add(playerId);
        }
      }
      foreach (var playerId in StalePlayers)
      {
        if (PlayerManager.RemotePlayers.TryGetValue(playerId, out var remote) && !remote.IsNullOrDestroyed())
        {
          UnityEngine.Object.Destroy(remote.gameObject);
        }
      }

      if (!LocalPlayer.Instance.IsNullOrDestroyed())
      {
        var localRendering = GameSettingsManager.Current.Rendering;
        LocalPlayer.Instance.SetColors(localRendering.PrimaryColor, localRendering.SecondaryColor);
        LocalPlayer.Instance.ApplyPets(
          local.PetCount,
          local.PetPositions,
          local.PetRotations);
      }
    }

    private static void UpdateLocalState()
    {
      var localPlayer = LocalPlayer.Instance;
      var originManager = OriginManager.Instance;
      if (localPlayer.IsNullOrDestroyed() || originManager.IsNullOrDestroyed()) return;

      var position = originManager.GetLocalPosition(localPlayer.transform.position);
      var rotation = originManager.GetLocalRotation(localPlayer.transform.rotation);
      EveryoneNative.SetPlayerPose(position, rotation);

      var scene = UnityHelper.GetScene();
      if (scene != _lastScene)
      {
        _lastScene = scene;
        if (!NoteManager.Instance.IsNullOrDestroyed())
        {
          NoteManager.Instance.Clear();
        }
      }

      var scaleSigns = localPlayer.transform.lossyScale.ToEveryoneSigns();
      EveryoneNative.SetLocalScene(
        scene,
        originManager.CurrentOriginId,
        scaleSigns.X,
        scaleSigns.Y,
        scaleSigns.Z);
    }

    private static void UpdateCameraPose()
    {
      var originManager = OriginManager.Instance;
      if (MainCamera == null || originManager.IsNullOrDestroyed())
      {
        EveryoneNative.SetCameraViewport(0f, 0f, 0f, 0f, 0f, 0f);
        return;
      }

      var cameraTransform = MainCamera.transform;
      var targetTexture = MainCamera.targetTexture;
      GetCameraProjection(MainCamera, out var scaleX, out var scaleY, out var fov);

      if (TryGetCameraViewport(MainCamera, targetTexture, out var viewport))
      {
        if (targetTexture != null && targetTexture.width > 0 && targetTexture.height > 0)
        {
          scaleX *= viewport.width / targetTexture.width;
          scaleY *= viewport.height / targetTexture.height;
        }
        EveryoneNative.SetCameraViewport(viewport.x, viewport.y, viewport.width, viewport.height, Screen.width, Screen.height);
      }
      else
      {
        if (targetTexture != null && targetTexture.width > 0 && targetTexture.height > 0)
        {
          scaleX *= (float)Screen.width / targetTexture.width;
          scaleY *= (float)Screen.height / targetTexture.height;
        }
        EveryoneNative.SetCameraViewport(0f, 0f, 0f, 0f, 0f, 0f);
      }

      EveryoneNative.SetCameraPose(
        originManager.GetLocalPosition(cameraTransform.position),
        originManager.GetLocalRotation(cameraTransform.rotation),
        scaleX,
        scaleY,
        fov);
    }

    private const float CameraSampleDistance = 1f;

    private static void GetCameraProjection(Camera camera, out float scaleX, out float scaleY, out float fov)
    {
      var cameraTransform = camera.transform;
      var origin = cameraTransform.position;
      var forward = cameraTransform.forward;
      var right = cameraTransform.right;
      var up = cameraTransform.up;
      var center = origin + forward * CameraSampleDistance;

      var centerPoint = camera.WorldToScreenPoint(center);
      var rightPoint = camera.WorldToScreenPoint(center + right * CameraSampleDistance);
      var upPoint = camera.WorldToScreenPoint(center + up * CameraSampleDistance);

      scaleX = rightPoint.x - centerPoint.x;
      scaleY = upPoint.y - centerPoint.y;

      if (scaleX <= 0f || scaleY <= 0f)
      {
        scaleX = 0f;
        scaleY = 0f;
      }

      if (camera.orthographic)
      {
        fov = 0f;
      }
      else
      {
        var verticalRadians = camera.fieldOfView * Mathf.Deg2Rad;
        fov = 2f * Mathf.Atan(Mathf.Tan(verticalRadians * 0.5f) * camera.aspect);
      }
    }

    private static bool TryGetCameraViewport(Camera camera, RenderTexture targetTexture, out Rect viewport)
    {
      viewport = default;
      if (camera == null) return false;

      LogViewportState(camera, targetTexture);

      if (targetTexture == null)
      {
        var pixelRect = camera.pixelRect;
        if (pixelRect.width <= 0f || pixelRect.height <= 0f) return false;

        viewport = new Rect(
          pixelRect.x,
          Screen.height - pixelRect.y - pixelRect.height,
          pixelRect.width,
          pixelRect.height);
        return true;
      }

      if (_viewportTexture != targetTexture ||
          _viewportScreenWidth != Screen.width ||
          _viewportScreenHeight != Screen.height)
      {
        RefreshViewportSource(targetTexture);
      }

      if (_viewportRenderer == null || _viewportDisplayCamera == null) return false;
      return TryProjectViewport(_viewportDisplayCamera, _viewportRenderer, out viewport);
    }

    private static void LogViewportState(Camera camera, RenderTexture targetTexture)
    {
      if (Screen.width == _loggedViewportScreenWidth &&
          Screen.height == _loggedViewportScreenHeight &&
          Screen.fullScreen == _loggedViewportFullScreen &&
          targetTexture == _loggedViewportTexture)
      {
        return;
      }

      _loggedViewportScreenWidth = Screen.width;
      _loggedViewportScreenHeight = Screen.height;
      _loggedViewportFullScreen = Screen.fullScreen;
      _loggedViewportTexture = targetTexture;

      var pixelRect = camera.pixelRect;
      EveryoneClientCore.Log(
        $"Viewport: screen={Screen.width}x{Screen.height} display={Display.main.systemWidth}x{Display.main.systemHeight} fullscreen={Screen.fullScreen} camera={camera.name} pixelRect={pixelRect.x},{pixelRect.y} {pixelRect.width}x{pixelRect.height} target={(targetTexture == null ? "none" : targetTexture.width + "x" + targetTexture.height)}");
    }

    private static void RefreshViewportSource(RenderTexture targetTexture)
    {
      _viewportTexture = targetTexture;
      _viewportRenderer = null;
      _viewportDisplayCamera = null;
      _viewportScreenWidth = Screen.width;
      _viewportScreenHeight = Screen.height;

      var displayCameras = new List<Camera>();
      foreach (var cameraObject in UnityHelper.FindObjectsOfType(typeof(Camera)))
      {
        var camera = cameraObject.As<Camera>();
        if (camera != null && camera.enabled && camera.gameObject.activeInHierarchy && camera.targetTexture == null)
        {
          displayCameras.Add(camera);
        }
      }

      if (displayCameras.Count == 0) return;

      foreach (var rendererObject in UnityHelper.FindObjectsOfType(typeof(Renderer)))
      {
        var renderer = rendererObject.As<Renderer>();
        if (renderer == null || !renderer.enabled || !renderer.gameObject.activeInHierarchy) continue;
        if (!RendererUsesTexture(renderer, targetTexture)) continue;

        foreach (var displayCamera in displayCameras)
        {
          if ((displayCamera.cullingMask & (1 << renderer.gameObject.layer)) == 0) continue;
          if (!TryProjectViewport(displayCamera, renderer, out var viewport)) continue;

          _viewportRenderer = renderer;
          _viewportDisplayCamera = displayCamera;
          EveryoneClientCore.Log(
            $"Viewport source: {renderer.name} via {displayCamera.name} rect={viewport.x},{viewport.y} {viewport.width}x{viewport.height} cameraPixelRect={displayCamera.pixelRect.x},{displayCamera.pixelRect.y} {displayCamera.pixelRect.width}x{displayCamera.pixelRect.height} cameraRect={displayCamera.rect.x},{displayCamera.rect.y} {displayCamera.rect.width}x{displayCamera.rect.height} aspect={displayCamera.aspect}");
          return;
        }
      }

      EveryoneClientCore.Log("Viewport source not found.");
    }

    private static bool RendererUsesTexture(Renderer renderer, RenderTexture targetTexture)
    {
      var material = renderer.sharedMaterial;
      if (MaterialUsesTexture(material, targetTexture)) return true;

      var materials = renderer.sharedMaterials;
      for (var i = 0; i < materials.Length; i++)
      {
        if (MaterialUsesTexture(materials[i], targetTexture)) return true;
      }

      return false;
    }

    private static bool MaterialUsesTexture(Material material, RenderTexture targetTexture)
    {
      return material != null && material.HasProperty("_MainTex") && material.mainTexture == targetTexture;
    }

    private static bool TryProjectViewport(Camera camera, Renderer renderer, out Rect viewport)
    {
      viewport = default;
      var bounds = renderer.bounds;
      var center = bounds.center;
      var extents = bounds.extents;
      var minX = float.PositiveInfinity;
      var minY = float.PositiveInfinity;
      var maxX = float.NegativeInfinity;
      var maxY = float.NegativeInfinity;

      for (var i = 0; i < 8; i++)
      {
        var corner = center + new Vector3(
          (i & 1) == 0 ? -extents.x : extents.x,
          (i & 2) == 0 ? -extents.y : extents.y,
          (i & 4) == 0 ? -extents.z : extents.z);
        var point = camera.WorldToScreenPoint(corner);
        if (point.z <= 0f) return false;

        minX = Mathf.Min(minX, point.x);
        minY = Mathf.Min(minY, point.y);
        maxX = Mathf.Max(maxX, point.x);
        maxY = Mathf.Max(maxY, point.y);
      }

      var width = maxX - minX;
      var height = maxY - minY;
      if (width <= 0f || height <= 0f) return false;

      viewport = new Rect(minX, Screen.height - maxY, width, height);
      return true;
    }

    internal void LateUpdate()
    {
      if (!_nativeStarted)
      {
        return;
      }

      UpdateCameraPose();
    }

    internal void Update()
    {
      if (!_nativeStarted)
      {
        return;
      }

      while (EveryoneNative.PollEvent(out var nativeEvent))
      {
        MessageHandler.HandleEvent(nativeEvent);
      }

      SyncRenderFrame();

      if (Time.realtimeSinceStartup - _localStateSendTime > LocalStateSendIntervalSeconds)
      {
        UpdateLocalState();
        _localStateSendTime = Time.realtimeSinceStartup;
      }

      if (Time.realtimeSinceStartup - _playerObjectCheckTime > PlayerObjectCheckRateSeconds)
      {
        CheckForPlayerObject();
        _playerObjectCheckTime = Time.realtimeSinceStartup;
      }
    }

    internal void OnDestroy()
    {
      GameSettingsManager.OnSettings -= OnSettings;

      OnApplicationQuit();
    }

    internal bool quitting;

    internal void OnApplicationQuit()
    {
      if (quitting) return;
      quitting = true;

      EveryoneNative.Shutdown();

      TryDestroy((typeof(Universe).Assembly.GetType("UniverseLib.UniversalBehaviour")
          .GetProperty("Instance", BindingFlags.Static | BindingFlags.NonPublic)
          .GetValue(null, null)
          as Component).gameObject);

      TryDestroy(this.gameObject);
    }

    internal void TryDestroy(GameObject obj)
    {
      try
      {
        if (obj)
          Destroy(obj);
      }
      catch { }
    }
  }
}
