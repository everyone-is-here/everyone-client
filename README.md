# Everyone Is Here!

The first universal multiplayer mod. Currently supporting Unity, Godot, and Unreal games. See people around you, communicate via text chat, proximity voice chat, leave text notes around game worlds. Everything you never wanted is now possible!

## How to use this

1. Download [Rai Pal](https://raicuparta.com/rai-pal/) if you haven't already.
2. Install it or just run it if it's a portable version.
3. Sign in to Rai Pal using the lil user button on the top right.
4. Join [Rai's Discord](https://discord.gg/T73ZPSR9Bx) if you want to unlock voice chat and some other stuff.
5. Find the game you wanna play multiplayer (if you're trying this out for the first time, probably a Unity first person game is a good place to start) and select that game.
6. Press "Install" for the "Everyone" mod in the Available Mods list for that game.
7. Press "Start Game" in Rai Pal.
8. The rest should be straightforward, but it's supposed to show something like "Press F3 to open Everyone's UI", and from there you should just be able to use it as expected.

## Which games work?

Depdends on the game engine. The mod currently supports Unity, Unreal, and Godot games.

### Unity and Godot

- Most first person games work with zero extra config (the camera is used as the player).
- Third person games require config adjustments so the mod can find the player position (otherwise falls back to the camera being considered the player).

### Unreal

- Currently the most limited version. Players and other objects are rendered to an overlay.
- Most games that [UE4SS](https://github.com/UE4SS-RE/RE-UE4SS) supports work with zero extra config, since Unreal games usually do a decent job at marking the player pawn as the uh player pawn.

### Other engines

- Currently no others, but it's relatively straightforward to support any PC game, or even games running via emulators and such. Feel free to ask your favorite evil AI to swallow up this repo and make a client for other engines.

## Game configs

Some games require config adjustments to work well with this mod. If you find a game that doesn't behave well, you can try making a config that fixes it!

The config schema is defined here: [everyone-config-schema.json](projects/library/schema/everyone-config-schema.json).

While running the mod in-game, you can use the command `/scene` (just type this in the chat) and it will try its best to copy the scene objects to the hierarchy. You or your evil AI friend can then use this information (together with the config schema) to build the perfect config for this game. Once you have a good config, you can submit it to the [Rai Pal Database](https://github.com/Raicuparta/rai-pal-db) so everyone gets the same config (otherwise it's pointless).

I understand these instructions are kinda lackluster right now, I'll improve this at some point. You can see some of the existing configs [here](https://github.com/Raicuparta/rai-pal-db/tree/production/public/config-db/1/everyone) for inspiration.
