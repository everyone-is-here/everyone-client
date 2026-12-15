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

        Instance = null;
    }

    private void Update()
    {
        if (Instance == null)
        {

            Instance = this;
        }
    }
}
