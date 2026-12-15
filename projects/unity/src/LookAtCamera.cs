using System;
using UnityEngine;

namespace EveryoneClient;

public class LookAtCamera : MonoBehaviour
{

    private const float TargetForwardOffset = -0.1f;

#if CPP
    public LookAtCamera(IntPtr ptr) : base(ptr) { }
#endif

    private void Update()
    {
        var camera = EveryoneClientBehaviour.MainCamera;
        if (!camera) return;

        transform.LookAt(camera.transform.position + camera.transform.forward * TargetForwardOffset, camera.transform.up);
    }
}