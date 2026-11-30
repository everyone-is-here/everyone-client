namespace EveryoneClient.Extensions;

public static class DataExtensions
{
    public static DataTypes.Vector3 ToEveryone(this UnityEngine.Vector3 vector3)
    {
        return new DataTypes.Vector3(vector3.x, vector3.y, vector3.z);
    }

    public static DataTypes.Quaternion ToEveryone(this UnityEngine.Quaternion quaternion)
    {
        return new DataTypes.Quaternion(quaternion.x, quaternion.y, quaternion.z, quaternion.w);
    }

    public static DataTypes.Bool3 ToEveryoneSigns(this UnityEngine.Vector3 vector3)
    {
        return new DataTypes.Bool3(vector3.x >= 0, vector3.y >= 0, vector3.z >= 0);
    }

    public static UnityEngine.Vector3 ToUnity(this DataTypes.Vector3 vector3)
    {
        return new UnityEngine.Vector3(vector3.X, vector3.Y, vector3.Z);
    }

    public static UnityEngine.Quaternion ToUnity(this DataTypes.Quaternion quaternion)
    {
        return new UnityEngine.Quaternion(quaternion.X, quaternion.Y, quaternion.Z, quaternion.W);
    }

    public static UnityEngine.Vector3 ToUnity(this DataTypes.Bool3 vector3)
    {
        return new UnityEngine.Vector3(vector3.X ? 1 : -1, vector3.Y ? 1 : -1, vector3.Z ? 1 : -1);
    }
}