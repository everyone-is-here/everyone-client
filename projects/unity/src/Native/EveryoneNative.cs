using System;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;
using EveryoneClient.Settings;

namespace EveryoneClient.Native
{
    public static class EveryoneNative
    {
        public const int KindPlayerUpdate = 1;
        public const int KindNote = 2;
        public const int KindSceneDump = 7;
        public const int KindSettingsReloaded = 8;
        public const int KindInspect = 9;
        public const int KindSearchObjects = 10;
        public const int KindListObjects = 11;
        public const int KindListChildren = 12;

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
            public int RequestId;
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

        [StructLayout(LayoutKind.Sequential)]
        public struct SearchQueryNative
        {
            public int ComponentLength;
            public int TagLength;
            public int ObjectNameLength;
            public int ChildPathLength;
            [MarshalAs(UnmanagedType.ByValArray, SizeConst = 128)] public byte[] Component;
            [MarshalAs(UnmanagedType.ByValArray, SizeConst = 128)] public byte[] Tag;
            [MarshalAs(UnmanagedType.ByValArray, SizeConst = 128)] public byte[] ObjectName;
            [MarshalAs(UnmanagedType.ByValArray, SizeConst = 128)] public byte[] ChildPath;

            public string ComponentText => Encoding.UTF8.GetString(Component, 0, ComponentLength);
            public string TagText => Encoding.UTF8.GetString(Tag, 0, TagLength);
            public string ObjectNameText => Encoding.UTF8.GetString(ObjectName, 0, ObjectNameLength);
            public string ChildPathText => Encoding.UTF8.GetString(ChildPath, 0, ChildPathLength);
        }

        [StructLayout(LayoutKind.Sequential)]
        public struct RenderingSettingsNative
        {
            public int ShaderNameLength;
            public int RenderQueue;
            public int Layer;
            public int SortOrder;
            [MarshalAs(UnmanagedType.ByValArray, SizeConst = 128)] public byte[] ShaderName;

            public string ShaderNameText => Encoding.UTF8.GetString(ShaderName, 0, ShaderNameLength);
        }

        [StructLayout(LayoutKind.Sequential)]
        public struct InspectionFilterNative
        {
            public int PathLength;
            public int NameLength;
            public int Depth;
            [MarshalAs(UnmanagedType.ByValArray, SizeConst = 512)] public byte[] Path;
            [MarshalAs(UnmanagedType.ByValArray, SizeConst = 128)] public byte[] Name;

            public string PathText => Encoding.UTF8.GetString(Path, 0, PathLength);
            public string NameText => Encoding.UTF8.GetString(Name, 0, NameLength);
        }

        private delegate int InitDelegate(IntPtr raiPalHost, IntPtr logPath);
        private delegate void ShutdownDelegate();
        private delegate void SubmitSceneDumpDelegate(IntPtr text, int copied);
        private delegate int ObjectSearchCountDelegate(int kind, int include);
        private delegate int ObjectSearchQueryDelegate(int kind, int include, int index, IntPtr outQuery);
        private delegate int InspectionQueryCountDelegate(int id, int include);
        private delegate int InspectionQueryDelegate(int id, int include, int index, IntPtr outQuery);
        private delegate int InspectionPageDelegate(int id);
        private delegate int InspectionFilterDelegate(int id, IntPtr outFilter);
        private delegate void SubmitInspectionResultDelegate(int id, IntPtr json);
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
        private delegate int RenderFrameDelegate(
            IntPtr local,
            IntPtr players, int maxPlayers, IntPtr playerCount,
            IntPtr collectibles, int maxCollectibles, IntPtr collectibleCount);

        private static bool _initialized;
        private static bool _loadFailed;
        private static IntPtr _handle = IntPtr.Zero;
        private static readonly int EventSize = Marshal.SizeOf(typeof(Event));

        private static InitDelegate _init;
        private static ShutdownDelegate _shutdown;
        private static SubmitSceneDumpDelegate _submitSceneDump;
        private static ObjectSearchCountDelegate _objectSearchCount;
        private static ObjectSearchQueryDelegate _objectSearchQuery;
        private static InspectionQueryCountDelegate _inspectionQueryCount;
        private static InspectionQueryDelegate _inspectionQuery;
        private static InspectionPageDelegate _inspectionOffset;
        private static InspectionPageDelegate _inspectionLimit;
        private static InspectionFilterDelegate _inspectionFilter;
        private static SubmitInspectionResultDelegate _submitInspectionResult;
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

            _init = GetExport<InitDelegate>("everyone_library_init");
            _shutdown = GetExport<ShutdownDelegate>("everyone_library_shutdown");
            _submitSceneDump = GetExport<SubmitSceneDumpDelegate>("everyone_library_submit_scene_dump");
            _objectSearchCount = GetExport<ObjectSearchCountDelegate>("everyone_library_object_search_count");
            _objectSearchQuery = GetExport<ObjectSearchQueryDelegate>("everyone_library_object_search_query");
            _inspectionQueryCount = GetExport<InspectionQueryCountDelegate>("everyone_library_inspection_query_count");
            _inspectionQuery = GetExport<InspectionQueryDelegate>("everyone_library_inspection_query");
            _inspectionOffset = GetExport<InspectionPageDelegate>("everyone_library_inspection_offset");
            _inspectionLimit = GetExport<InspectionPageDelegate>("everyone_library_inspection_limit");
            _inspectionFilter = GetExport<InspectionFilterDelegate>("everyone_library_inspection_filter");
            _submitInspectionResult = GetExport<SubmitInspectionResultDelegate>("everyone_library_submit_inspection_result");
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

            if (_init == null || _pollEvent == null || _setPlayerPose == null)
            {
                EveryoneClientCore.LogError("everyone-library is missing required exports.");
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

            IntPtr buffer = Marshal.AllocHGlobal(Marshal.SizeOf(typeof(ShapeBox)));
            try
            {
                if (_shapeBox(shape, index, buffer) != 1)
                {
                    return false;
                }

                box = (ShapeBox)Marshal.PtrToStructure(buffer, typeof(ShapeBox));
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

                evt = (Event)Marshal.PtrToStructure(buffer, typeof(Event));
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

            int playerSize = Marshal.SizeOf(typeof(RenderPlayer));
            int collectibleSize = Marshal.SizeOf(typeof(RenderCollectible));
            IntPtr localPtr = Marshal.AllocHGlobal(Marshal.SizeOf(typeof(RenderLocal)));
            IntPtr playersPtr = Marshal.AllocHGlobal(playerSize * players.Length);
            IntPtr playerCountPtr = Marshal.AllocHGlobal(sizeof(int));
            IntPtr collectiblesPtr = Marshal.AllocHGlobal(collectibleSize * collectibles.Length);
            IntPtr collectibleCountPtr = Marshal.AllocHGlobal(sizeof(int));
            try
            {
                int result = _renderFrame(
                    localPtr, playersPtr, players.Length, playerCountPtr,
                    collectiblesPtr, collectibles.Length, collectibleCountPtr);

                local = (RenderLocal)Marshal.PtrToStructure(localPtr, typeof(RenderLocal));
                playerCount = Marshal.ReadInt32(playerCountPtr);
                collectibleCount = Marshal.ReadInt32(collectibleCountPtr);

                for (int i = 0; i < playerCount; i++)
                {
                    players[i] = (RenderPlayer)Marshal.PtrToStructure(
                        new IntPtr(playersPtr.ToInt64() + i * playerSize), typeof(RenderPlayer));
                }

                for (int i = 0; i < collectibleCount; i++)
                {
                    collectibles[i] = (RenderCollectible)Marshal.PtrToStructure(
                        new IntPtr(collectiblesPtr.ToInt64() + i * collectibleSize), typeof(RenderCollectible));
                }
                return result;
            }
            finally
            {
                Marshal.FreeHGlobal(localPtr);
                Marshal.FreeHGlobal(playersPtr);
                Marshal.FreeHGlobal(playerCountPtr);
                Marshal.FreeHGlobal(collectiblesPtr);
                Marshal.FreeHGlobal(collectibleCountPtr);
            }
        }

        public static float GetUnitsPerMeter()
        {
            return _unitsPerMeter?.Invoke() ?? 1f;
        }

        public static void SubmitSceneDump(string text, bool copied)
        {
            if (_submitSceneDump == null)
            {
                return;
            }

            using (var textPtr = new Utf8String(text))
            {
                _submitSceneDump(textPtr.Pointer, copied ? 1 : 0);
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
            int size = Marshal.SizeOf(typeof(SearchQueryNative));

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

                    result[i] = ReadSearchQuery(buffer);
                }
                finally
                {
                    Marshal.FreeHGlobal(buffer);
                }
            }

            return result;
        }

        public static GameSettings.SearchQuery[] GetInspectionQueries(int id, bool include)
        {
            if (_inspectionQueryCount == null || _inspectionQuery == null)
            {
                return new GameSettings.SearchQuery[0];
            }

            int includeFlag = include ? 1 : 0;
            int count = _inspectionQueryCount(id, includeFlag);
            var result = new GameSettings.SearchQuery[count];
            int size = Marshal.SizeOf(typeof(SearchQueryNative));

            for (int i = 0; i < count; i++)
            {
                IntPtr buffer = Marshal.AllocHGlobal(size);
                try
                {
                    if (_inspectionQuery(id, includeFlag, i, buffer) != 1)
                    {
                        result[i] = new GameSettings.SearchQuery();
                        continue;
                    }

                    result[i] = ReadSearchQuery(buffer);
                }
                finally
                {
                    Marshal.FreeHGlobal(buffer);
                }
            }

            return result;
        }

        public static int GetInspectionOffset(int id)
        {
            return _inspectionOffset?.Invoke(id) ?? 0;
        }

        public static int GetInspectionLimit(int id)
        {
            return _inspectionLimit?.Invoke(id) ?? 0;
        }

        public static InspectionFilterNative GetInspectionFilter(int id)
        {
            var empty = new InspectionFilterNative
            {
                Path = new byte[512],
                Name = new byte[128]
            };
            if (_inspectionFilter == null)
            {
                return empty;
            }

            int size = Marshal.SizeOf(typeof(InspectionFilterNative));
            IntPtr buffer = Marshal.AllocHGlobal(size);
            try
            {
                if (_inspectionFilter(id, buffer) != 1)
                {
                    return empty;
                }
                return (InspectionFilterNative)Marshal.PtrToStructure(buffer, typeof(InspectionFilterNative));
            }
            finally
            {
                Marshal.FreeHGlobal(buffer);
            }
        }

        public static void SubmitInspectionResult(int id, string json)
        {
            if (_submitInspectionResult == null)
            {
                return;
            }

            using (var jsonPtr = new Utf8String(json))
            {
                _submitInspectionResult(id, jsonPtr.Pointer);
            }
        }

        private static GameSettings.SearchQuery ReadSearchQuery(IntPtr buffer)
        {
            var query = (SearchQueryNative)Marshal.PtrToStructure(buffer, typeof(SearchQueryNative));
            return new GameSettings.SearchQuery
            {
                Component = query.ComponentText,
                Tag = query.TagText,
                ObjectName = query.ObjectNameText,
                ChildPath = query.ChildPathText,
            };
        }

        public static GameSettings.RenderingSettings GetRenderingSettings()
        {
            var result = new GameSettings.RenderingSettings();
            if (_renderingSettings == null)
            {
                return result;
            }

            IntPtr buffer = Marshal.AllocHGlobal(Marshal.SizeOf(typeof(RenderingSettingsNative)));
            try
            {
                if (_renderingSettings(buffer) != 1)
                {
                    return result;
                }

                var native = (RenderingSettingsNative)Marshal.PtrToStructure(buffer, typeof(RenderingSettingsNative));
                result.ShaderName = native.ShaderNameText;
                result.RenderQueue = native.RenderQueue;
                result.Layer = native.Layer;
                result.SortOrder = native.SortOrder;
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
