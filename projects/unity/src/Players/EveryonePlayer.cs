using System;
using System.Collections.Generic;
using EveryoneClient.Extensions;
using UnityEngine;
using EveryoneClient.UniverseLib.Utility;

namespace EveryoneClient.Players;

public class EveryonePlayer : MonoBehaviour
{
    private readonly List<Pet> _pets = new();

#if CPP
    public EveryonePlayer(IntPtr ptr) : base(ptr) { }
#endif

    public void SetPets(int count)
    {
        while (_pets.Count < count) _pets.Add(Pet.Create(this));
        while (_pets.Count > count)
        {
            var index = _pets.Count - 1;
            var pet = _pets[index];
            _pets.RemoveAt(index);
            if (!pet.IsNullOrDestroyed()) Destroy(pet.gameObject);
        }
    }

    public void ApplyPets(int count, float[] positions, float[] rotations)
    {
        SetPets(count);
        for (var i = 0; i < _pets.Count; i++)
        {
            var pet = _pets[i];
            if (pet.IsNullOrDestroyed()) continue;
            pet.ApplyTransform(
                new Vector3(positions[i * 3], positions[i * 3 + 1], positions[i * 3 + 2]),
                new Quaternion(rotations[i * 4], rotations[i * 4 + 1], rotations[i * 4 + 2], rotations[i * 4 + 3]));
        }
    }

    protected virtual void OnDestroy()
    {
        SetPets(0);
    }
}