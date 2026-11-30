# Everyone Client

Public client for the Everyone multiplayer mod.

The engine-agnostic work lives in `projects/library` (connecting to the server and to Rai Pal). Per-engine mods live under `projects/{godot,unity,unreal,overlay}` and talk only to the native library. The wire format is shared with the server through `projects/protocol`.

Do not add comments to your changes. Only exception is for extremely weird hacks that need to be explained. It should be extremely rare that you need to add new comments, since there's no reason to explain what the code does.

Keep docs extremely minimal and succint. Avoid mentioning implementation details and specific file names etc that could easily become out of sync between docs and code.

If at any point you realize a human could solve a problem you're having very easily, simply stop and ask for assistance instead of spinning around endlessly trying to find a workaround.

For building, always use the build script `projects/build-client.sh --local`, optionally specifying one engine if you're just testing one engine. Do this whenever you make changes so that they're ready to test.

If Rai Pal is mentioned, check for the repo in ~/Repos/rai-pal, and possibly read the AGENTS.md in there for context.

If you're on NixOs and need some unavailable command for testing something, use the `comma` command.
