using System;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;
using EveryoneClient.Settings;
using CsBindgen;

namespace EveryoneClient.Native
{
    public static class EveryoneNative
    {
        public const int KindPlayerUpdate = 1;
        public const int KindNote = 2;
        public const int KindSceneDump = 7;
        public const int KindSettingsReloaded = 8;

        public const int SearchLocalPlayer = 0;
        public const int SearchMainCamera = 1;
        public const int SearchOrigin = 2;

        [StructLayout(LayoutKind.Sequential)]
        public struct Event
        {
            public int Kind;
            public int PlayerId;
            public int Scene;
            public int Origin;
            public int PetCount;
            [MarshalAs(UnmanagedType.ByValArray, SizeConst = 3)] public int[] ScaleSigns;
            [MarshalAs(UnmanagedType.ByValArray, SizeConst = 3)] public float[] Position;
            [MarshalAs(UnmanagedType.ByValArray, SizeConst = 4)] public float[] Rotation;
            public int CollectibleId;
        }

        [StructLayout(LayoutKind.Sequential)]
        public struct ShapeBox
        {
            [MarshalAs(UnmanagedType.ByValArray, SizeConst = 3)] public float[] Position;
            [MarshalAs(UnmanagedType.ByValArray, SizeConst = 4)] public float[] Rotation;
            [MarshalAs(UnmanagedType.ByValArray, SizeConst = 3)] public float[] Scale;
            public int Mesh;
            public int Material;
        }

        [StructLayout(LayoutKind.Sequential)]
        public struct RenderPlayer
        {
            public int Id;
            public int PetCount;
            [MarshalAs(UnmanagedType.ByValArray, SizeConst = 3)] public int[] ScaleSigns;
            [MarshalAs(UnmanagedType.ByValArray, SizeConst = 3)] public float[] Position;
            [MarshalAs(UnmanagedType.ByValArray, SizeConst = 4)] public float[] Rotation;
            [MarshalAs(UnmanagedType.ByValArray, SizeConst = 12)] public float[] PetPositions;
            [MarshalAs(UnmanagedType.ByValArray, SizeConst = 16)] public float[] PetRotations;
        }

        [StructLayout(LayoutKind.Sequential)]
        public struct RenderCollectible
        {
            public int Id;
            [MarshalAs(UnmanagedType.ByValArray, SizeConst = 3)] public float[] Position;
            public int Origin;
        }

        [StructLayout(LayoutKind.Sequential)]
        public struct RenderLocal
        {
            public int HasPlayer;
            public int HasCamera;
            public int PetCount;
            [MarshalAs(UnmanagedType.ByValArray, SizeConst = 3)] public float[] PlayerPosition;
            [MarshalAs(UnmanagedType.ByValArray, SizeConst = 4)] public float[] PlayerRotation;
            [MarshalAs(UnmanagedType.ByValArray, SizeConst = 12)] public float[] PetPositions;
            [MarshalAs(UnmanagedType.ByValArray, SizeConst = 16)] public float[] PetRotations;
            [MarshalAs(UnmanagedType.ByValArray, SizeConst = 3)] public float[] CameraPosition;
            [MarshalAs(UnmanagedType.ByValArray, SizeConst = 3)] public float[] CameraForward;
            [MarshalAs(UnmanagedType.ByValArray, SizeConst = 3)] public float[] CameraRight;
            [MarshalAs(UnmanagedType.ByValArray, SizeConst = 3)] public float[] CameraUp;
            public float CameraScaleX;
            public float CameraScaleY;
            public float CameraFov;
        }


        private delegate int AbiVersionDelegate();
        private delegate int InitDelegate(IntPtr raiPalHost, IntPtr logPath);
        private delegate void ShutdownDelegate();
        private delegate void SubmitSceneDumpDelegate(IntPtr sceneName, IntPtr text);
        private delegate int ObjectSearchCountDelegate(int kind, int include);
        private delegate int ObjectSearchQueryDelegate(int kind, int include, int index, IntPtr outQuery);
        private delegate int RenderingSettingsDelegate(IntPtr outSettings);
        private delegate float UnitsPerMeterDelegate();
        private delegate int OriginIdDelegate(IntPtr path);
        private delegate void SetOriginTransformDelegate(
            int id,
            float positionX, float positionY, float positionZ,
            float rotationX, float rotationY, float rotationZ, float rotationW);
        private delegate void ClearOriginsDelegate();
        private delegate void SetCameraModeDelegate(int firstPerson);
        private delegate void SetEngineSpaceDelegate(
            float unitsPerMeter,
            float rightX, float rightY, float rightZ,
            float forwardX, float forwardY, float forwardZ,
            float upX, float upY, float upZ);
        private delegate void SetPlayerPoseDelegate(
            float positionX, float positionY, float positionZ,
            float rotationX, float rotationY, float rotationZ, float rotationW);
        private delegate void SetCameraDelegate(
            float positionX, float positionY, float positionZ,
            float rotationX, float rotationY, float rotationZ, float rotationW,
            float scaleX, float scaleY, float fov);
        private delegate void SetCameraViewportDelegate(
            float x, float y, float width, float height, float screenWidth, float screenHeight);
        private delegate void SetSceneDelegate(int scene, int origin, int signX, int signY, int signZ);
        private delegate int ShapeBoxCountDelegate(int shape);
        private delegate int ShapeBoxDelegate(int shape, int index, IntPtr outBox);
        private delegate int PollDelegate(IntPtr outEvent);
        private delegate int RenderFrameDelegate(IntPtr frame);

        private static bool _initialized;
        private static bool _loadFailed;
        private static IntPtr _handle = IntPtr.Zero;
        private static readonly int EventSize = Marshal.SizeOf(typeof(EveryoneClientEvent));

        private static AbiVersionDelegate _abiVersion;
        private static InitDelegate _init;
        private static ShutdownDelegate _shutdown;
        private static SubmitSceneDumpDelegate _submitSceneDump;
        private static ObjectSearchCountDelegate _objectSearchCount;
        private static ObjectSearchQueryDelegate _objectSearchQuery;
        private static RenderingSettingsDelegate _renderingSettings;
        private static UnitsPerMeterDelegate _unitsPerMeter;
        private static OriginIdDelegate _originId;
        private static SetOriginTransformDelegate _setOriginTransform;
        private static ClearOriginsDelegate _clearOrigins;
        private static SetCameraModeDelegate _setCameraMode;
        private static SetEngineSpaceDelegate _setEngineSpace;
        private static SetPlayerPoseDelegate _setPlayerPose;
        private static SetCameraDelegate _setCamera;
        private static SetCameraViewportDelegate _setCameraViewport;
        private static SetSceneDelegate _setLocalScene;
        private static ShapeBoxCountDelegate _shapeBoxCount;
        private static ShapeBoxDelegate _shapeBox;
        private static PollDelegate _pollEvent;
        private static RenderFrameDelegate _renderFrame;

        public static bool Start(string raiPalHost)
        {
            if (_initialized)
            {
                return true;
            }

            if (_loadFailed)
            {
                return false;
            }

            if (!LoadLibrary())
            {
                _loadFailed = true;
                return false;
            }

            _abiVersion = GetExport<AbiVersionDelegate>("everyone_library_abi_version");
            _init = GetExport<InitDelegate>("everyone_library_init");
            _shutdown = GetExport<ShutdownDelegate>("everyone_library_shutdown");
            _submitSceneDump = GetExport<SubmitSceneDumpDelegate>("everyone_library_submit_scene_dump");
            _objectSearchCount = GetExport<ObjectSearchCountDelegate>("everyone_library_object_search_count");
            _objectSearchQuery = GetExport<ObjectSearchQueryDelegate>("everyone_library_object_search_query");
            _renderingSettings = GetExport<RenderingSettingsDelegate>("everyone_library_rendering_settings");
            _unitsPerMeter = GetExport<UnitsPerMeterDelegate>("everyone_library_units_per_meter");
            _originId = GetExport<OriginIdDelegate>("everyone_library_origin_id");
            _setOriginTransform = GetExport<SetOriginTransformDelegate>("everyone_library_set_origin_transform");
            _clearOrigins = GetExport<ClearOriginsDelegate>("everyone_library_clear_origins");
            _setCameraMode = GetExport<SetCameraModeDelegate>("everyone_library_set_camera_mode");
            _setEngineSpace = GetExport<SetEngineSpaceDelegate>("everyone_library_set_engine_space");
            _setPlayerPose = GetExport<SetPlayerPoseDelegate>("everyone_library_set_player_pose");
            _setCamera = GetExport<SetCameraDelegate>("everyone_library_set_camera");
            _setCameraViewport = GetExport<SetCameraViewportDelegate>("everyone_library_set_camera_viewport");
            _setLocalScene = GetExport<SetSceneDelegate>("everyone_library_set_local_scene");
            _shapeBoxCount = GetExport<ShapeBoxCountDelegate>("everyone_library_shape_box_count");
            _shapeBox = GetExport<ShapeBoxDelegate>("everyone_library_shape_box");
            _pollEvent = GetExport<PollDelegate>("everyone_library_poll_event");
            _renderFrame = GetExport<RenderFrameDelegate>("everyone_library_render_frame");

            if (_abiVersion == null || _init == null || _pollEvent == null || _setPlayerPose == null)
            {
                EveryoneClientCore.LogError("everyone-library is missing required exports.");
                _loadFailed = true;
                return false;
            }

            int abiVersion = _abiVersion();
            if (abiVersion != 2)
            {
                EveryoneClientCore.LogError($"everyone-library ABI {abiVersion} does not match the client (2).");
                _loadFailed = true;
                return false;
            }

            using (var raiPalPtr = new Utf8String(raiPalHost))
            using (var logPtr = new Utf8String(GetLogPath()))
            {
                int result = _init(raiPalPtr.Pointer, logPtr.Pointer);
                if (result != 0)
                {
                    EveryoneClientCore.LogError($"everyone-library failed to initialize (code {result}).");
                    _loadFailed = true;
                    return false;
                }
            }

            _initialized = true;
            // Unity resolves the auto preset through the camera, which is first person.
            SetCameraMode(firstPerson: true);
            SetEngineSpace(1f, 1f, 0f, 0f, 0f, 0f, 1f, 0f, 1f, 0f);
            EveryoneClientCore.Log("everyone-library initialized.");
            return true;
        }

        public static void Shutdown()
        {
            if (_shutdown != null)
            {
                _shutdown();
            }
        }

        public static void SetCameraMode(bool firstPerson)
        {
            _setCameraMode?.Invoke(firstPerson ? 1 : 0);
        }

        public static void SetEngineSpace(
            float unitsPerMeter,
            float rightX, float rightY, float rightZ,
            float forwardX, float forwardY, float forwardZ,
            float upX, float upY, float upZ)
        {
            _setEngineSpace?.Invoke(
                unitsPerMeter,
                rightX, rightY, rightZ,
                forwardX, forwardY, forwardZ,
                upX, upY, upZ);
        }

        public static void SetPlayerPose(
            UnityEngine.Vector3 position,
            UnityEngine.Quaternion rotation)
        {
            if (_setPlayerPose == null)
            {
                return;
            }

            _setPlayerPose(
                position.x, position.y, position.z,
                rotation.x, rotation.y, rotation.z, rotation.w);
        }

        public static void SetCameraPose(
            UnityEngine.Vector3 position,
            UnityEngine.Quaternion rotation,
            float scaleX,
            float scaleY,
            float fov)
        {
            if (_setCamera == null)
            {
                return;
            }

            _setCamera(
                position.x, position.y, position.z,
                rotation.x, rotation.y, rotation.z, rotation.w,
                scaleX, scaleY, fov);
        }

        public static void SetCameraViewport(float x, float y, float width, float height, float screenWidth, float screenHeight)
        {
            if (_setCameraViewport == null)
            {
                return;
            }

            _setCameraViewport(x, y, width, height, screenWidth, screenHeight);
        }

        public static void SetLocalScene(int scene, int origin, bool signX, bool signY, bool signZ)
        {
            if (_setLocalScene == null)
            {
                return;
            }

            _setLocalScene(scene, origin, signX ? 1 : 0, signY ? 1 : 0, signZ ? 1 : 0);
        }

        public static int ShapeBoxCount(int shape)
        {
            return _shapeBoxCount?.Invoke(shape) ?? 0;
        }

        public static bool TryGetShapeBox(int shape, int index, out ShapeBox box)
        {
            box = default;
            if (_shapeBox == null)
            {
                return false;
            }

            IntPtr buffer = Marshal.AllocHGlobal(Marshal.SizeOf(typeof(CsBindgen.ShapeBox)));
            try
            {
                if (_shapeBox(shape, index, buffer) != 1)
                {
                    return false;
                }

                unsafe
                {
                    var native = (CsBindgen.ShapeBox)Marshal.PtrToStructure(buffer, typeof(CsBindgen.ShapeBox));
                    box = new ShapeBox
                    {
                        Position = ReadFloats(native.position, 3),
                        Rotation = ReadFloats(native.rotation, 4),
                        Scale = ReadFloats(native.scale, 3),
                        Mesh = native.mesh,
                        Material = native.material,
                    };
                }
                return true;
            }
            finally
            {
                Marshal.FreeHGlobal(buffer);
            }
        }

        public static bool PollEvent(out Event evt)
        {
            evt = default;
            if (_pollEvent == null)
            {
                return false;
            }

            IntPtr buffer = Marshal.AllocHGlobal(EventSize);
            try
            {
                if (_pollEvent(buffer) != 1)
                {
                    return false;
                }

                unsafe
                {
                    var native = (EveryoneClientEvent)Marshal.PtrToStructure(buffer, typeof(EveryoneClientEvent));
                    evt = new Event
                    {
                        Kind = native.kind,
                        PlayerId = native.player_id,
                        Scene = native.scene,
                        Origin = native.origin,
                        PetCount = native.pet_count,
                        CollectibleId = native.collectible_id,
                        ScaleSigns = ReadInts(native.scale_signs, 3),
                        Position = ReadFloats(native.position, 3),
                        Rotation = ReadFloats(native.rotation, 4),
                    };
                }
                return true;
            }
            finally
            {
                Marshal.FreeHGlobal(buffer);
            }
        }

        public static int RenderFrame(
            out RenderLocal local,
            RenderPlayer[] players,
            out int playerCount,
            RenderCollectible[] collectibles,
            out int collectibleCount)
        {
            local = default;
            playerCount = 0;
            collectibleCount = 0;
            if (_renderFrame == null)
            {
                return 0;
            }

            int playerSize = Marshal.SizeOf(typeof(EveryoneRenderPlayer));
            int collectibleSize = Marshal.SizeOf(typeof(EveryoneRenderCollectible));
            IntPtr framePtr = Marshal.AllocHGlobal(Marshal.SizeOf(typeof(EveryoneRenderFrame)));
            IntPtr localPtr = Marshal.AllocHGlobal(Marshal.SizeOf(typeof(EveryoneRenderLocal)));
            IntPtr playersPtr = Marshal.AllocHGlobal(playerSize * players.Length);
            IntPtr collectiblesPtr = Marshal.AllocHGlobal(collectibleSize * collectibles.Length);
            try
            {
                unsafe
                {
                    var frame = new EveryoneRenderFrame
                    {
                        local = (EveryoneRenderLocal*)localPtr,
                        players = (EveryoneRenderPlayer*)playersPtr,
                        max_players = players.Length,
                        collectibles = (EveryoneRenderCollectible*)collectiblesPtr,
                        max_collectibles = collectibles.Length,
                    };
                    Marshal.StructureToPtr(frame, framePtr, false);
                }
                int result = _renderFrame(framePtr);
                var output = (EveryoneRenderFrame)Marshal.PtrToStructure(framePtr, typeof(EveryoneRenderFrame));

                unsafe { local = ReadLocal(output.local); }
                playerCount = output.player_count;
                collectibleCount = output.collectible_count;

                for (int i = 0; i < playerCount; i++)
                {
                    unsafe { players[i] = ReadPlayer((EveryoneRenderPlayer*)new IntPtr(playersPtr.ToInt64() + i * playerSize)); }
                }

                for (int i = 0; i < collectibleCount; i++)
                {
                    unsafe { collectibles[i] = ReadCollectible((EveryoneRenderCollectible*)new IntPtr(collectiblesPtr.ToInt64() + i * collectibleSize)); }
                }
                return result;
            }
            finally
            {
                Marshal.FreeHGlobal(framePtr);
                Marshal.FreeHGlobal(localPtr);
                Marshal.FreeHGlobal(playersPtr);
                Marshal.FreeHGlobal(collectiblesPtr);
            }
        }

        private static unsafe int[] ReadInts(int* source, int count)
        {
            var result = new int[count];
            for (int i = 0; i < count; i++)
            {
                result[i] = source[i];
            }
            return result;
        }

        private static unsafe float[] ReadFloats(float* source, int count)
        {
            var result = new float[count];
            for (int i = 0; i < count; i++)
            {
                result[i] = source[i];
            }
            return result;
        }

        private static unsafe string ReadUtf8(byte* source, int count)
        {
            if (count <= 0)
            {
                return string.Empty;
            }
            var bytes = new byte[count];
            Marshal.Copy((IntPtr)source, bytes, 0, count);
            return Encoding.UTF8.GetString(bytes);
        }

        private static unsafe RenderLocal ReadLocal(EveryoneRenderLocal* pointer)
        {
            var native = (EveryoneRenderLocal)Marshal.PtrToStructure((IntPtr)pointer, typeof(EveryoneRenderLocal));
            return new RenderLocal
            {
                HasPlayer = native.has_player,
                HasCamera = native.has_camera,
                PetCount = native.pet_count,
                PlayerPosition = ReadFloats(native.player_position, 3),
                PlayerRotation = ReadFloats(native.player_rotation, 4),
                PetPositions = ReadFloats(native.pet_positions, 12),
                PetRotations = ReadFloats(native.pet_rotations, 16),
                CameraPosition = ReadFloats(native.camera_position, 3),
                CameraForward = ReadFloats(native.camera_forward, 3),
                CameraRight = ReadFloats(native.camera_right, 3),
                CameraUp = ReadFloats(native.camera_up, 3),
                CameraScaleX = native.camera_scale_x,
                CameraScaleY = native.camera_scale_y,
                CameraFov = native.camera_fov,
            };
        }

        private static unsafe RenderPlayer ReadPlayer(EveryoneRenderPlayer* pointer)
        {
            var native = (EveryoneRenderPlayer)Marshal.PtrToStructure((IntPtr)pointer, typeof(EveryoneRenderPlayer));
            return new RenderPlayer
            {
                Id = native.id,
                PetCount = native.pet_count,
                ScaleSigns = ReadInts(native.scale_signs, 3),
                Position = ReadFloats(native.position, 3),
                Rotation = ReadFloats(native.rotation, 4),
                PetPositions = ReadFloats(native.pet_positions, 12),
                PetRotations = ReadFloats(native.pet_rotations, 16),
            };
        }

        private static unsafe RenderCollectible ReadCollectible(EveryoneRenderCollectible* pointer)
        {
            var native = (EveryoneRenderCollectible)Marshal.PtrToStructure((IntPtr)pointer, typeof(EveryoneRenderCollectible));
            return new RenderCollectible
            {
                Id = native.id,
                Position = ReadFloats(native.position, 3),
                Origin = native.origin,
            };
        }
        public static float GetUnitsPerMeter()
        {
            return _unitsPerMeter?.Invoke() ?? 1f;
        }

        public static void SubmitSceneDump(string sceneName, string text)
        {
            if (_submitSceneDump == null)
            {
                return;
            }

            using (var namePtr = new Utf8String(sceneName))
            using (var textPtr = new Utf8String(text))
            {
                _submitSceneDump(namePtr.Pointer, textPtr.Pointer);
            }
        }

        public static int GetOriginId(string path)
        {
            if (_originId == null)
            {
                return 0;
            }

            using (var pathPtr = new Utf8String(path))
            {
                return _originId(pathPtr.Pointer);
            }
        }

        public static void SetOriginTransform(int id, UnityEngine.Vector3 position, UnityEngine.Quaternion rotation)
        {
            _setOriginTransform?.Invoke(
                id,
                position.x, position.y, position.z,
                rotation.x, rotation.y, rotation.z, rotation.w);
        }

        public static void ClearOrigins()
        {
            _clearOrigins?.Invoke();
        }

        public static GameSettings.SearchQuery[] GetSearchQueries(int kind, bool include)
        {
            if (_objectSearchCount == null || _objectSearchQuery == null)
            {
                return new GameSettings.SearchQuery[0];
            }

            int includeFlag = include ? 1 : 0;
            int count = _objectSearchCount(kind, includeFlag);
            var result = new GameSettings.SearchQuery[count];
            int size = Marshal.SizeOf(typeof(EveryoneSearchQuery));

            for (int i = 0; i < count; i++)
            {
                IntPtr buffer = Marshal.AllocHGlobal(size);
                try
                {
                    if (_objectSearchQuery(kind, includeFlag, i, buffer) != 1)
                    {
                        result[i] = new GameSettings.SearchQuery();
                        continue;
                    }

                    unsafe { result[i] = ReadSearchQuery(buffer); }
                }
                finally
                {
                    Marshal.FreeHGlobal(buffer);
                }
            }

            return result;
        }

        private static unsafe GameSettings.SearchQuery ReadSearchQuery(IntPtr buffer)
        {
            var query = (EveryoneSearchQuery)Marshal.PtrToStructure(buffer, typeof(EveryoneSearchQuery));
            return new GameSettings.SearchQuery
            {
                Component = ReadUtf8(query.component, query.component_len),
                Tag = ReadUtf8(query.tag, query.tag_len),
                ObjectName = ReadUtf8(query.object_name, query.object_name_len),
                ChildPath = ReadUtf8(query.child_path, query.child_path_len),
            };
        }

        public static GameSettings.RenderingSettings GetRenderingSettings()
        {
            var result = new GameSettings.RenderingSettings();
            if (_renderingSettings == null)
            {
                return result;
            }

            IntPtr buffer = Marshal.AllocHGlobal(Marshal.SizeOf(typeof(EveryoneRenderingSettings)));
            try
            {
                if (_renderingSettings(buffer) != 1)
                {
                    return result;
                }

                unsafe
                {
                    var native = (EveryoneRenderingSettings)Marshal.PtrToStructure(buffer, typeof(EveryoneRenderingSettings));
                    result.ShaderName = ReadUtf8(native.shader_name, native.shader_name_len);
                    result.RenderQueue = native.render_queue;
                    result.Layer = native.layer;
                    result.SortOrder = native.sort_order;
                }
            }
            finally
            {
                Marshal.FreeHGlobal(buffer);
            }

            return result;
        }

        private static string GetLogPath()
        {
            string directory = Path.GetDirectoryName(typeof(EveryoneNative).Assembly.Location)
                ?? Directory.GetCurrentDirectory();
            return Path.Combine(directory, "everyone-library.log");
        }

        private static bool LoadLibrary()
        {
            string directory = Path.GetDirectoryName(typeof(EveryoneNative).Assembly.Location)
                ?? Directory.GetCurrentDirectory();
            // Chained Combine: the net35 Mono leg has no four-argument overload.
            string path = Path.Combine(
                Path.Combine(Path.Combine(directory, "native"), GetPlatformFolder()),
                GetLibraryName());

            if (!File.Exists(path))
            {
                EveryoneClientCore.LogWarning($"everyone-library not found at \"{path}\".");
                return false;
            }

            _handle = IsWindows
                ? WindowsLoadLibrary(path)
                : LinuxDlopen(path, RTLD_NOW);

            if (_handle == IntPtr.Zero)
            {
                EveryoneClientCore.LogWarning($"everyone-library: failed to load \"{path}\".");
                return false;
            }

            return true;
        }

        // Windows runtime here includes Wine/Proton.
        private static bool IsWindows =>
            Environment.OSVersion.Platform == PlatformID.Win32NT;

        private static string GetLibraryName()
        {
            return IsWindows ? "everyone_library.dll" : "libeveryone_library.so";
        }

        // A 32-bit game cannot load a 64-bit library, and Wine/Proton games are
        // Windows processes, so pick the folder by OS and process bitness.
        private static string GetPlatformFolder()
        {
            // IntPtr.Size rather than Environment.Is64BitProcess: the Mono leg
            // targets .NET 3.5, which predates that property.
            bool is64Bit = IntPtr.Size == 8;

            if (IsWindows)
            {
                return is64Bit ? "win-x64" : "win-x86";
            }

            return is64Bit ? "linux-x86_64" : "linux-x86";
        }

        private static T GetExport<T>(string name) where T : class
        {
            IntPtr address = IsWindows
                ? WindowsGetProcAddress(_handle, name)
                : LinuxDlsym(_handle, name);

            if (address == IntPtr.Zero)
            {
                return null;
            }

            return Marshal.GetDelegateForFunctionPointer(address, typeof(T)) as T;
        }

        private const int RTLD_NOW = 2;

        [DllImport("kernel32.dll", EntryPoint = "LoadLibraryW", CharSet = CharSet.Unicode, SetLastError = true)]
        private static extern IntPtr WindowsLoadLibrary(string path);

        [DllImport("kernel32.dll", EntryPoint = "GetProcAddress", CharSet = CharSet.Ansi, SetLastError = true)]
        private static extern IntPtr WindowsGetProcAddress(IntPtr module, string name);

        [DllImport("libc.so.6", EntryPoint = "dlopen")]
        private static extern IntPtr LinuxDlopen(string path, int flags);

        [DllImport("libc.so.6", EntryPoint = "dlsym")]
        private static extern IntPtr LinuxDlsym(IntPtr handle, string name);

        private sealed class Utf8String : IDisposable
        {
            public IntPtr Pointer { get; }

            public Utf8String(string value)
            {
                if (value == null)
                {
                    Pointer = IntPtr.Zero;
                    return;
                }

                byte[] bytes = Encoding.UTF8.GetBytes(value + "\0");
                Pointer = Marshal.AllocHGlobal(bytes.Length);
                Marshal.Copy(bytes, 0, Pointer, bytes.Length);
            }

            public void Dispose()
            {
                if (Pointer != IntPtr.Zero)
                {
                    Marshal.FreeHGlobal(Pointer);
                }
            }
        }
    }
}
