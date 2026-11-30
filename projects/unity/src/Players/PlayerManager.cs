using System.Collections.Generic;

namespace EveryoneClient.Players;

public static class PlayerManager
{
    public static readonly Dictionary<int, RemotePlayer> RemotePlayers = new();
}
