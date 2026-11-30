using System;
using UnityEngine;

namespace EveryoneClient;

public class LookAtCamera : MonoBehaviour
{
    // Padding so objects spawned under the player (notes) stay visible.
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