using EveryoneClient.Native;
using EveryoneClient.Notes;
using EveryoneClient.Players;
using EveryoneClient.Collectibles;
using EveryoneClient.Generated;
using EveryoneClient.DataTypes;

namespace EveryoneClient;

public static class MessageHandler
{
  public static void HandleEvent(EveryoneNative.Event nativeEvent)
  {
    switch (nativeEvent.Kind)
    {
      case EveryoneNative.KindPlayerUpdate:
        OnPlayerUpdate(ToPlayerUpdate(nativeEvent));
        break;
      case EveryoneNative.KindNote:
        OnNote(ToNote(nativeEvent));
        break;
      case EveryoneNative.KindCollectibleNearby:
        OnCollectibleNearby(ToCollectibleNearby(nativeEvent));
        break;
    }
  }

  private static PlayerUpdateBroadcastPayload ToPlayerUpdate(EveryoneNative.Event e)
  {
    return new PlayerUpdateBroadcastPayload
    {
      PlayerId = e.PlayerId,
      Scene = e.Scene,
      Position = new Vector3(e.Position[0], e.Position[1], e.Position[2]),
      Rotation = new Quaternion(e.Rotation[0], e.Rotation[1], e.Rotation[2], e.Rotation[3]),
      ScaleSigns = new Bool3(e.ScaleSigns[0] != 0, e.ScaleSigns[1] != 0, e.ScaleSigns[2] != 0),
      Origin = e.Origin,
      HasPet = e.HasPet != 0,
    };
  }

  private static NoteBroadcastPayload ToNote(EveryoneNative.Event e)
  {
    return new NoteBroadcastPayload
    {
      Position = new Vector3(e.Position[0], e.Position[1], e.Position[2]),
      Rotation = new Quaternion(e.Rotation[0], e.Rotation[1], e.Rotation[2], e.Rotation[3]),
      Origin = e.Origin,
    };
  }

  private static CollectibleNearbyPayload ToCollectibleNearby(EveryoneNative.Event e)
  {
    return new CollectibleNearbyPayload
    {
      CollectibleId = e.CollectibleId,
      Position = new Vector3(e.Position[0], e.Position[1], e.Position[2]),
      Origin = e.Origin,
    };
  }

  private static void OnPlayerUpdate(PlayerUpdateBroadcastPayload payload)
  {
    if (payload.PlayerId == -1) return;

    PlayerManager.RemotePlayers.TryGetValue(payload.PlayerId, out var remotePlayer);

    if (remotePlayer == null)
    {
      remotePlayer = RemotePlayer.Create(payload.PlayerId);
      if (remotePlayer != null)
      {
        PlayerManager.RemotePlayers[payload.PlayerId] = remotePlayer;
      }
    }

    if (remotePlayer == null) return;

    remotePlayer.UpdateTransform(payload.ScaleSigns, payload.Origin);
  }

  private static void OnNote(NoteBroadcastPayload payload)
  {
    NoteObject.Create(payload);
  }

  private static void OnCollectibleNearby(CollectibleNearbyPayload payload)
  {
    CollectibleObject.Create(payload);
  }
}
