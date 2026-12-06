using EveryoneClient.DataTypes;

namespace EveryoneClient.Generated
{
    public struct NoteBroadcastPayload
    {
        public Vector3 Position;
        public Quaternion Rotation;
        public int Origin;
    }

    public struct PlayerUpdateBroadcastPayload
    {
        public int PlayerId;
        public int Scene;
        public Vector3 Position;
        public Quaternion Rotation;
        public Bool3 ScaleSigns;
        public int Origin;
        public int PetCount;
    }
}
