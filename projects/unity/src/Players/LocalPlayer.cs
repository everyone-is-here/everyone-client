using UnityEngine;
using System;
using EveryoneClient.Extensions;

namespace EveryoneClient.Players;

public class LocalPlayer : EveryonePlayer
{
    public static LocalPlayer Instance { get; private set; }

#if CPP
    public LocalPlayer(IntPtr ptr) : base(ptr) { }
#endif

    public static void Create(GameObject gameObject)
    {
        if (Instance != null)
        {
            Destroy(Instance);
        }
        gameObject.AddComponentSafe<LocalPlayer>();
    }

    protected override void OnDestroy()
    {
        base.OnDestroy();
        // This wouldn't normally be needed,
        // but in il2cpp mods accessing this could cause a garbage collector exception.
        Instance = null;
    }

    private void Update()
    {
        if (Instance == null)
        {
            // Since we need to manually reset Instance to null in OnDestroy,
            // We have to make sure to only set it up again one frame later.
            // Otherwise the null could override the new instance being created.
            Instance = this;
        }
    }
}
