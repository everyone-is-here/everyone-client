using System;

namespace EveryoneClient.DataTypes;

[Serializable]
public class Vector3
{
    public float X { get; protected set; }
    public float Y { get; protected set; }
    public float Z { get; protected set; }

    public Vector3(float x, float y, float z)
    {
        X = x;
        Y = y;
        Z = z;
    }

    public Vector3(string commaSeparatedValues)
    {
        if (string.IsNullOrEmpty(commaSeparatedValues)) return;

        var stringParts = commaSeparatedValues.Split(',');
        if (stringParts.Length == 3 &&
            float.TryParse(stringParts[0], out var x) &&
            float.TryParse(stringParts[1], out var y) &&
            float.TryParse(stringParts[2], out var z))
        {
            X = x;
            Y = y;
            Z = z;
        }
    }

    public override string ToString()
    {
        return $"{X},{Y},{Z}";
    }
}