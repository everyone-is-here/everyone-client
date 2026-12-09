# Game Identity Signals

Current matching uses only the normalized executable stem, which false-positives easily (`game.exe`, `launcher.exe`, etc.) and can also split renamed executables.

## Signals by engine

| Engine | Signal | Stability | Notes |
|---|---|---|---|
| Unity 4–6 | `Application.productName` | Stable | Best general Unity signal |
| Unity 4–6 | `Application.companyName` | Stable | Good disambiguator; often `DefaultCompany` |
| Unity 4–6 | `Application.identifier` | Stable | Bundle/package ID; mostly mobile, often empty on desktop |
| Unity 5.4+ | `Application.cloudProjectId` | Stable + unique | Strong when present; often empty |
| Unity 5.6+ | `Application.buildGUID` | Per build | **Do not use for identity** |
| Godot 3/4 | `ProjectSettings.get_setting("application/config/name")` | Stable | Main Godot "inner name"; can be translated/overridden |
| Godot 3/4 | `application/config/custom_user_dir_name` | Stable-ish | Only set when custom user dir is used |
| Godot 3/4 | `application/config/version` | Per patch | Metadata only |
| Unreal 4/5 | `FApp::GetProjectName()` | Stable | Usually the `.uproject` name; often close to exe/folder |
| Unreal 4/5 | `UGeneralProjectSettings::ProjectID` | Stable + unique | Real project GUID from `DefaultGame.ini` |
| Unreal 4/5 | `UGeneralProjectSettings::ProjectName` / `CompanyName` | Stable | Human-facing names |
| Unreal 4/5 | Build/project version | Per build | Metadata only |

Unreal `ProjectID` is reachable via UE4SS reflection, e.g. `StaticFindObject("/Script/EngineSettings.Default__GeneralProjectSettings").ProjectID`. Test on real UE4/UE5 games and fall back if stripped/custom engines omit it.

Godot has **no project GUID**. Godot 4 resource UIDs are per-resource, and `OS.get_unique_id()` is a device ID. Project name is effectively the only extra Godot signal.

Optional engine-agnostic signal: **Steam AppID** — stable across patches, coarse, and strong, but only for Steam builds.

## Matching policy

Do not build a strict composite key. Version strings, hashes, and `buildGUID` change per build and would split compatible game versions. Existing notes/collectibles/configs are keyed by `game_name`, so replacing the key outright would orphan data.

Keep normalized exe name as the coarse fallback/canonical key and collect signals alongside it:

```text
engine:        unity | godot | unreal
exe:           normalized executable stem
project_name:  Unity productName / Godot application name / UE ProjectName
company_name:  Unity companyName / UE CompanyName
project_uid:   Unity cloudProjectId / UE ProjectID / optional Steam AppID
```

Resolve strongest first:

1. Exact stable UID (`cloudProjectId`, Unreal `ProjectID`, Steam AppID).
2. Engine + project name + company name.
3. Exact exe name, if unambiguous.
4. Otherwise create a new game and record the signals as aliases.

Missing signals lower confidence; they should not reject a match. The server should own canonicalization and alias resolution; engine bindings should only report raw signals.

## Implementation touch points

- `client/projects/library/src/game_id.rs`: return a signal struct, not just a normalized string.
- Unity/Godot/Unreal bindings: report raw engine signals.
- `JoinPayload`: carry optional signal fields.
- Server: resolve `game_name` through an alias table instead of replacing it; preserve existing rows.
