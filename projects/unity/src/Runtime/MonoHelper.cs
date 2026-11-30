#if MONO

using System;
using UnityEngine;

namespace EveryoneClient.Runtime
{
    public class MonoHelper : UERuntimeHelper
    {
        public override void SetupEvents()
        {
            try
            {
                Application.logMessageReceived += Application_logMessageReceived;
            }
            catch (Exception ex)
            {
                EveryoneClientCore.LogWarning($"Failed to set up log interception: {ex}");
            }
        }

        private void Application_logMessageReceived(string condition, string stackTrace, LogType type)
             => EveryoneClientCore.Log($"[Unity] [{type}] {condition}\n{stackTrace}");
    }
}

#endif