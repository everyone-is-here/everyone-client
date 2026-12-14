using System;
using EveryoneClient.Extensions;
using EveryoneClient.Helpers;
using EveryoneClient.Players;
using EveryoneClient.Settings;
using UnityEngine;
using EveryoneClient.UniverseLib;
using EveryoneClient.UniverseLib.Utility;
using EveryoneClient;
using Vector3 = UnityEngine.Vector3;
using Quaternion = UnityEngine.Quaternion;
using EveryoneClient.Generated;

namespace EveryoneClient.Notes;

public class NoteObject : MonoBehaviour
{
  private const float MinDistanceToCamera = 0.3f;

  private NoteBroadcastPayload _note;
  private GameObject _noteDot;
  private EveryoneMesh[] _meshes;
  private float _minDistanceToCamera = MinDistanceToCamera;

#if CPP
    public NoteObject(IntPtr ptr) : base(ptr) { }
#endif

  public static NoteObject Create(NoteBroadcastPayload note)
  {
    var instance = new GameObject().AddComponentSafe<NoteObject>();
    instance.name = "EveryoneNote";
    instance._note = note;
    NoteManager.Instance.AddNote(instance);

    return instance;
  }

  private void Start()
  {
    gameObject.AddComponentSafe<LookAtCamera>();
    gameObject.transform.parent = OriginManager.Instance.GetOriginTransform(_note.Origin);
    gameObject.transform.localPosition = _note.Position.ToUnity();

    _noteDot = new GameObject()
    {
      name = "NoteDot"
    };
    _meshes = ShapeCatalog.Build(_noteDot.transform, ShapeType.NoteDot);
    foreach (var mesh in _meshes)
    {
      if (mesh != null) mesh.SetColors(Color.white, Color.black);
    }

    _noteDot.transform.parent = transform;
    _noteDot.transform.localPosition = Vector3.zero;
    _noteDot.transform.localRotation = _note.Rotation.ToUnity();

    GameSettingsManager.OnSettings += OnSettings;
  }

  private void OnDestroy()
  {
    GameSettingsManager.OnSettings -= OnSettings;
  }

  private void OnSettings(GameSettings settings)
  {
    _noteDot.transform.localScale = Vector3.one * settings.UnitsPerMeter;
    _minDistanceToCamera = MinDistanceToCamera * settings.UnitsPerMeter;
  }

  private void LateUpdate()
  {
    if (_noteDot == null || EveryoneClientBehaviour.MainCamera.IsNullOrDestroyed()) return;

    _noteDot.SetActive(
      Vector3.Distance(EveryoneClientBehaviour.MainCamera.transform.position, transform.position) >= _minDistanceToCamera);
  }

  // Mirrors the server's placement so a draft lines up with the submitted note.
  public void SetPosition(Vector3 position, int origin)
  {
    _note.Position = position.ToEveryone();
    _note.Origin = origin;

    var originTransform = OriginManager.Instance.GetOriginTransform(origin);
    if (transform.parent != originTransform)
    {
      transform.parent = originTransform;
    }

    transform.localPosition = position;
  }
}
