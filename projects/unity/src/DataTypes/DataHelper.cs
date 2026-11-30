using System;
using System.Security;
using System.Text;

namespace EveryoneClient.DataTypes;

public static class DataHelper
{
    private static int ToBytes(float value, byte[] bytes, int byteOffset, int floatCountOffset)
    {
        return ToBytes(value, bytes, byteOffset + sizeof(float) * floatCountOffset);
    }

    public static int ToBytes(Vector3 value, byte[] bytes, int byteOffset)
    {
        return
            ToBytes(value.X, bytes, byteOffset, 0) +
            ToBytes(value.Y, bytes, byteOffset, 1) +
            ToBytes(value.Z, bytes, byteOffset, 2);
    }

    public static int ToBytes(Quaternion value, byte[] bytes, int byteOffset)
    {
        return
            ToBytes(value.X, bytes, byteOffset, 0) +
            ToBytes(value.Y, bytes, byteOffset, 1) +
            ToBytes(value.Z, bytes, byteOffset, 2) +
            ToBytes(value.W, bytes, byteOffset, 3);
    }

    public static int ToBytes(string value, byte[] bytes, int offset = 0)
    {
        var byteCount = Encoding.UTF8.GetBytes(value, 0, value.Length, bytes, offset + sizeof(int));
        ToBytes(byteCount, bytes, offset);
        return byteCount + sizeof(int);
    }

    public static int ToVector3(out Vector3 result, byte[] bytes, int byteOffset)
    {
        var byteCount =
            ToFloat(out var valueX, bytes, byteOffset, 0) +
            ToFloat(out var valueY, bytes, byteOffset, 1) +
            ToFloat(out var valueZ, bytes, byteOffset, 2);

        result = new Vector3(valueX, valueY, valueZ);

        return byteCount;
    }

    public static int ToQuaternion(out Quaternion result, byte[] bytes, int byteOffset)
    {
        var byteCount =
            ToFloat(out var valueX, bytes, byteOffset, 0) +
            ToFloat(out var valueY, bytes, byteOffset, 1) +
            ToFloat(out var valueZ, bytes, byteOffset, 2) +
            ToFloat(out var valueW, bytes, byteOffset, 3);

        result = new Quaternion(valueX, valueY, valueZ, valueW);

        return byteCount;
    }

    public static int ToString(out string result, byte[] bytes, int offset)
    {
        var countByteCount = ToInt(out var stringByteCount, bytes, offset);
        result = Encoding.UTF8.GetString(bytes, offset + sizeof(int), stringByteCount);
        return countByteCount + stringByteCount;
    }

    // IntToBytes version that doesn't allocate a new byte[4] each time.
    // -> important for MMO scale networking performance.
    public static int ToBytes(int value, byte[] bytes, int offset = 0)
    {
        bytes[offset + 0] = (byte)(value >> 24);
        bytes[offset + 1] = (byte)(value >> 16);
        bytes[offset + 2] = (byte)(value >> 8);
        bytes[offset + 3] = (byte)value;

        return sizeof(int);
    }

    public static int ToBytes(bool value, byte[] bytes, int offset = 0)
    {
        bytes[offset] = (byte)(value ? 1 : 0);
        return sizeof(bool);
    }

    public static int ToBytes(Bool3 value, byte[] bytes, int offset = 0)
    {
        return ToBytes(value.X, bytes, offset) +
               ToBytes(value.Y, bytes, offset + 1) +
               ToBytes(value.Z, bytes, offset + 2);
    }

    public static unsafe int ToBytes(float value, byte[] bytes, int offset = 0)
    {
        return ToBytes(*(int*)&value, bytes, offset);
    }

    private static int ToFloat(out float result, byte[] bytes, int byteOffset, int floatCountOffset)
    {
        return ToFloat(out result, bytes, byteOffset + sizeof(float) * floatCountOffset);
    }

    public static unsafe int ToFloat(out float result, byte[] bytes, int startIndex)
    {
        var size = ToInt(out var intResult, bytes, startIndex);
        result = *(float*)&intResult;
        return size;
    }

    [SecuritySafeCritical]
    public static int ToInt(out int result, byte[] bytes, int startIndex = 0)
    {
        result = (bytes[startIndex] << 24) |
                 (bytes[startIndex + 1] << 16) |
                 (bytes[startIndex + 2] << 8) |
                 bytes[startIndex + 3];

        return sizeof(int);
    }

    public static int ToBool(out bool result, byte[] bytes, int startIndex = 0)
    {
        result = Convert.ToBoolean(bytes[startIndex]);
        return sizeof(bool);
    }

    public static int ToBool3(out Bool3 result, byte[] bytes, int offset)
    {
        var size = ToBool(out var x, bytes, offset) +
                   ToBool(out var y, bytes, offset + 1) +
                   ToBool(out var z, bytes, offset + 2);
        result = new Bool3(x, y, z);
        return size;
    }

    public static int ToEnum<TEnum>(out TEnum result, byte[] bytes, int startIndex) where TEnum : Enum
    {
        var size = ToInt(out var intResult, bytes, startIndex);
        result = (TEnum)(object)intResult;
        return size;
    }
}