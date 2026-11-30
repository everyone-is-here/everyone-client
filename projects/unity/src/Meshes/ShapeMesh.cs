using UnityEngine;

namespace EveryoneClient;

public static class ShapeMesh
{
  public enum MeshType
  {
    Cube,
    Quad,
  }

  private static Mesh _quad;
  private static Mesh _cube;

  public static EveryoneMesh Create(Transform parent, EveryoneMesh.MaterialVariant materialVariant, MeshType meshType)
  {
    var instance = EveryoneMesh.Create(parent, materialVariant);
    var mesh = GetMesh(meshType);
    instance.SetMesh(mesh);
    return instance;
  }

  public static Mesh GetMesh(MeshType meshType)
  {
    return meshType == MeshType.Cube ? Cube : Quad;
  }

  public static Mesh Quad => _quad != null ? _quad : _quad = CreateQuad();

  public static Mesh Cube => _cube != null ? _cube : _cube = CreateCube();

  private static Mesh CreateQuad() => EveryoneMesh.MakeMesh(
    "EveryoneMesh:shape:quad",
    [
      new Vector3(-0.5f, -0.5f, 0f),
      new Vector3(0.5f, -0.5f, 0f),
      new Vector3(0.5f, 0.5f, 0f),
      new Vector3(-0.5f, 0.5f, 0f),
    ],
    [
      0, 1, 2,
      0, 2, 3
    ],
    [
      new Vector2(0f, 0f),
      new Vector2(1f, 0f),
      new Vector2(1f, 1f),
      new Vector2(0f, 1f),
    ]);

  private static Mesh CreateCube() => EveryoneMesh.MakeMesh(
    "EveryoneMesh:shape:cube",
    [
      // Front
      new Vector3(-0.5f, -0.5f, 0.5f),
      new Vector3(0.5f, -0.5f, 0.5f),
      new Vector3(0.5f, 0.5f, 0.5f),
      new Vector3(-0.5f, 0.5f, 0.5f),
      // Back
      new Vector3(0.5f, -0.5f, -0.5f),
      new Vector3(-0.5f, -0.5f, -0.5f),
      new Vector3(-0.5f, 0.5f, -0.5f),
      new Vector3(0.5f, 0.5f, -0.5f),
      // Left
      new Vector3(-0.5f, -0.5f, -0.5f),
      new Vector3(-0.5f, -0.5f, 0.5f),
      new Vector3(-0.5f, 0.5f, 0.5f),
      new Vector3(-0.5f, 0.5f, -0.5f),
      // Right
      new Vector3(0.5f, -0.5f, 0.5f),
      new Vector3(0.5f, -0.5f, -0.5f),
      new Vector3(0.5f, 0.5f, -0.5f),
      new Vector3(0.5f, 0.5f, 0.5f),
      // Top
      new Vector3(-0.5f, 0.5f, 0.5f),
      new Vector3(0.5f, 0.5f, 0.5f),
      new Vector3(0.5f, 0.5f, -0.5f),
      new Vector3(-0.5f, 0.5f, -0.5f),
      // Bottom
      new Vector3(-0.5f, -0.5f, -0.5f),
      new Vector3(0.5f, -0.5f, -0.5f),
      new Vector3(0.5f, -0.5f, 0.5f),
      new Vector3(-0.5f, -0.5f, 0.5f),
    ],
    [
      0, 1, 2, 0, 2, 3,
      4, 5, 6, 4, 6, 7,
      8, 9, 10, 8, 10, 11,
      12, 13, 14, 12, 14, 15,
      16, 17, 18, 16, 18, 19,
      20, 21, 22, 20, 22, 23,
    ],
    [
      new Vector2(0f, 0f), new Vector2(1f, 0f), new Vector2(1f, 1f), new Vector2(0f, 1f),
      new Vector2(0f, 0f), new Vector2(1f, 0f), new Vector2(1f, 1f), new Vector2(0f, 1f),
      new Vector2(0f, 0f), new Vector2(1f, 0f), new Vector2(1f, 1f), new Vector2(0f, 1f),
      new Vector2(0f, 0f), new Vector2(1f, 0f), new Vector2(1f, 1f), new Vector2(0f, 1f),
      new Vector2(0f, 0f), new Vector2(1f, 0f), new Vector2(1f, 1f), new Vector2(0f, 1f),
      new Vector2(0f, 0f), new Vector2(1f, 0f), new Vector2(1f, 1f), new Vector2(0f, 1f),
    ]);
}