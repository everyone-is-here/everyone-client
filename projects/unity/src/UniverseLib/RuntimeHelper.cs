using System;
using System.Collections;
using UnityEngine;

namespace EveryoneClient.UniverseLib
{
    /// <summary>
    /// Class to help with some differences between Mono and Il2Cpp Runtimes.
    /// </summary>
    public abstract class RuntimeHelper
    {
        internal static RuntimeHelper Instance { get; private set; }

        internal static void Init()
        {
#if CPP
            Instance = new Runtime.Il2Cpp.Il2CppProvider();
#else
            Instance = new Runtime.Mono.MonoProvider();
#endif
            Instance.OnInitialize();
        }

        protected internal abstract void OnInitialize();

        /// <summary>
        /// Start any <see cref="IEnumerator"/> as a <see cref="Coroutine"/>, handled by UniverseLib's <see cref="MonoBehaviour"/> Instance.
        /// </summary>
        public static Coroutine StartCoroutine(IEnumerator routine)
            => Instance.Internal_StartCoroutine(routine);

        protected internal abstract Coroutine Internal_StartCoroutine(IEnumerator routine);

        /// <summary>
        /// Helper to invoke Unity's <see cref="Resources.FindObjectsOfTypeAll"/> method.
        /// </summary>
        public static T[] FindObjectsOfTypeAll<T>() where T : UnityEngine.Object
            => Instance.Internal_FindObjectsOfTypeAll<T>();

        /// <summary>
        /// Helper to invoke Unity's <see cref="Resources.FindObjectsOfTypeAll}"/> method.
        /// </summary>
        public static UnityEngine.Object[] FindObjectsOfTypeAll(Type type)
            => Instance.Internal_FindObjectsOfTypeAll(type);

        protected internal abstract T[] Internal_FindObjectsOfTypeAll<T>() where T : UnityEngine.Object;

        protected internal abstract UnityEngine.Object[] Internal_FindObjectsOfTypeAll(Type type);
    }
}
