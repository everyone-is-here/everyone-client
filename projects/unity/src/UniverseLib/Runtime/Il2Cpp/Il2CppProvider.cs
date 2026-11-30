#if CPP
using System;
using System.Collections.Generic;
using System.Linq;
using System.Reflection;
using UnityEngine;
using UnityEngine.Events;
using UnityEngine.SceneManagement;
using System.Collections;
using UnityEngine.UI;
using UnityEngine.EventSystems;
using HarmonyLib;
using EveryoneClient.UniverseLib.Utility;
using EveryoneClient;

#if INTEROP
using Il2CppInterop.Runtime;
using Il2CppInterop.Runtime.InteropTypes.Arrays;
#else
using UnhollowerRuntimeLib;
using UnhollowerBaseLib;
#endif

namespace EveryoneClient.UniverseLib.Runtime.Il2Cpp
{
    internal class Il2CppProvider : RuntimeHelper
    {
        internal delegate IntPtr d_FindObjectsOfTypeAll(IntPtr type);

        protected internal override void OnInitialize()
        {
            new Il2CppTextureHelper();
        }

        /// <inheritdoc/>
        protected internal override Coroutine Internal_StartCoroutine(IEnumerator routine)
            => UniversalBehaviour.Instance.StartCoroutine(routine.WrapToIl2Cpp());

        /// <inheritdoc/>
        protected internal override UnityEngine.Object[] Internal_FindObjectsOfTypeAll(Type type)
        {
            return new Il2CppReferenceArray<UnityEngine.Object>(
                    ICallManager.GetICallUnreliable<d_FindObjectsOfTypeAll>(
                        "UnityEngine.Resources::FindObjectsOfTypeAll",
                        "UnityEngine.ResourcesAPIInternal::FindObjectsOfTypeAll") // Unity 2020+ updated to this
                    .Invoke(Il2CppType.From(type).Pointer));
        }

        /// <inheritdoc/>
        protected internal override T[] Internal_FindObjectsOfTypeAll<T>()
        {
            return new Il2CppReferenceArray<T>(
                    ICallManager.GetICallUnreliable<d_FindObjectsOfTypeAll>(
                        "UnityEngine.Resources::FindObjectsOfTypeAll",
                        "UnityEngine.ResourcesAPIInternal::FindObjectsOfTypeAll") // Unity 2020+ updated to this
                    .Invoke(Il2CppType.From(typeof(T)).Pointer));
        }
    }
}
#endif