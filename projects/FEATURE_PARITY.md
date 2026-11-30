# Client feature parity

Unity is the reference implementation. This tracks what each engine still
needs. Rendering in the shared native overlay (Unreal) and in-game via the mod
(Unity, Godot) both count as implemented.

- **Unity** (`unity/src`): reference implementation.
- **Godot 3/4** (`godot/godot-3/everyone-3.gd`, `godot-4/everyone-4.gd`): full 3D feature set (players, pets, notes, origins); 2D games get remote-player markers only.
- **Unreal** (`unreal/EveryoneClient/dllmain.cpp`): renders through the native overlay — a circle plus name per player, a circle per pet, and note dots with centered text on reveal; no scale signs or origins.

## Shared today (in `library`)

Networking, auth/token, event queue, scene filtering, shared shape
definitions, spatial audio, voice, the native overlay (including world
projection and distance culling for overlay-rendered clients), note/command
sending, logging. All wrappers get these for free.

## Feature matrix

| Feature | Unity | Godot 3 | Godot 4 | Unreal |
|---|---|---|---|---|
| Local transform + scene | yes | yes | yes | yes |
| Engine space (units + axes) | yes | yes | yes | yes |
| Remote player | full model | model | model | overlay marker |
| Remote interpolation | native | native | native | native |
| Scale signs | yes | yes | yes | no |
| Name label | overlay | overlay | overlay | overlay |
| Proximity culling (hide own model) | yes | yes | yes | n/a (overlay) |
| 2D mode support | n/a (3D) | marker only | marker only | no |
| Origin / floating origin | yes | group | group | no |
| Pet | yes | yes | yes | yes |
| Notes (dot + text + reveal) | yes | yes | yes | yes |
| Collectibles | yes | no (shape shared) | no (shape shared) | no (shape shared) |
| Config file / settings | yes | defaults only | defaults only | defaults only |
| Shader/material fallback | yes | basic | basic | n/a (overlay) |

## Engine-side vs native-side

The library owns everything engine-agnostic: networking/auth, event queue,
scene filtering, shape definitions, spatial audio/voice, note/command sending,
logging, config parsing, and the simulation that feeds rendering —
interpolation of remote players and pets, note reveal, idle timeout/removal, the
camera basis, base scale and per-game offsets. Both the overlay and the
in-engine renderers read the same native frame, so that logic exists once.

Each mod keeps what needs an engine API: finding and reading the local player,
camera, and origins, scene hashing, object search, spawning meshes/materials,
billboarding notes, proximity hiding, 2D markers (Godot only), and collectibles.
Text (player names and note reveals) is always rendered by the overlay; mods
render shapes but never text, and only Unity feeds the library a config path.
