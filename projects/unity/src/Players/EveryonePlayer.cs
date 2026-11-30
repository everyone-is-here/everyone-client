using System;
using EveryoneClient.Extensions;
using UnityEngine;
using EveryoneClient.UniverseLib.Utility;

namespace EveryoneClient.Players;

public class EveryonePlayer : MonoBehaviour
{
    private Pet _pet;

#if CPP
    public EveryonePlayer(IntPtr ptr) : base(ptr) { }
#endif

    public void SetPet(bool hasPet)
    {
        if (hasPet && _pet.IsNullOrDestroyed()) SpawnPet();
        else if (!hasPet && !_pet.IsNullOrDestroyed()) KillPet();
    }

    public void ApplyPet(bool hasPet, Vector3 position, Quaternion rotation)
    {
        SetPet(hasPet);
        if (!_pet.IsNullOrDestroyed()) _pet.ApplyTransform(position, rotation);
    }

    private void SpawnPet()
    {
        _pet = Pet.Create(this);
    }

    private void KillPet()
    {
        if (!_pet.IsNullOrDestroyed()) Destroy(_pet.gameObject);
        _pet = null;
    }

    protected virtual void OnDestroy()
    {
        KillPet();
    }
}