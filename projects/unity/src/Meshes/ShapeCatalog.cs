using EveryoneClient.Native;
using UnityEngine;

namespace EveryoneClient;

public enum ShapeType
{
    Player = 0,
    Pet = 1,
    Collectible = 2,
    NoteDot = 3,
}

public static class ShapeCatalog
{
    public static EveryoneMesh[] Build(Transform parent, ShapeType shape)
    {
        var count = EveryoneNative.ShapeBoxCount((int)shape);
        var meshes = new EveryoneMesh[count];

        for (var i = 0; i < count; i++)
        {
            if (!EveryoneNative.TryGetShapeBox((int)shape, i, out var box))
            {
                continue;
            }

            var instance = ShapeMesh.Create(
                parent,
                (EveryoneMesh.MaterialVariant)box.Material,
                (ShapeMesh.MeshType)box.Mesh);

            instance.transform.localPosition = new Vector3(box.Position[0], box.Position[1], box.Position[2]);
            instance.transform.localRotation = new Quaternion(box.Rotation[0], box.Rotation[1], box.Rotation[2], box.Rotation[3]);
            instance.transform.localScale = new Vector3(box.Scale[0], box.Scale[1], box.Scale[2]);

            meshes[i] = instance;
        }

        return meshes;
    }
}
