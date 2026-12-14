using System;
using System.Collections.Generic;
using EveryoneClient.Extensions;
using UnityEngine;
using EveryoneClient.UniverseLib.Utility;

namespace EveryoneClient.Players;

public class EveryonePlayer : MonoBehaviour
{
    private readonly List<Pet> _pets = new();
    protected Color PrimaryColor = Color.white;
    protected Color SecondaryColor = Color.black;

#if CPP
    public EveryonePlayer(IntPtr ptr) : base(ptr) { }
#endif

    public void SetColors(Color primary, Color secondary)
    {
        PrimaryColor = primary;
        SecondaryColor = secondary;
        ApplyColors(primary, secondary);
        foreach (var pet in _pets)
        {
            if (!pet.IsNullOrDestroyed()) pet.SetColors(primary, secondary);
        }
    }

    protected virtual void ApplyColors(Color primary, Color secondary) { }

    public void SetPets(int count)
    {
        while (_pets.Count < count)
        {
            var pet = Pet.Create(this);
            pet.SetColors(PrimaryColor, SecondaryColor);
            _pets.Add(pet);
        }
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