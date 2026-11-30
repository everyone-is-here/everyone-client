#if MONO
using System;
using System.Collections;
using UnityEngine;

namespace EveryoneClient.UniverseLib.Runtime.Mono
{
    internal class MonoProvider : RuntimeHelper
    {
        protected internal override void OnInitialize()
        {
            new MonoTextureHelper();
        }

        /// <inheritdoc/>
        protected internal override Coroutine Internal_StartCoroutine(IEnumerator routine)
            => UniversalBehaviour.Instance.StartCoroutine(routine);

        /// <inheritdoc/>
        protected internal override UnityEngine.Object[] Internal_FindObjectsOfTypeAll(Type type)
            => Resources.FindObjectsOfTypeAll(type);

        protected internal override T[] Internal_FindObjectsOfTypeAll<T>()
            => Resources.FindObjectsOfTypeAll<T>();
    }
}

#endif