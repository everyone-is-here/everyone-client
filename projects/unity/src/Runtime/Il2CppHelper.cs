#if CPP
using System;
using UnityEngine;

namespace EveryoneClient.Runtime
{
    public class Il2CppHelper : UERuntimeHelper
    {
        public override void SetupEvents()
        {
            try
            {
                Application.add_logMessageReceived(new Action<string, string, LogType>(Application_logMessageReceived));
            }
            catch (Exception ex)
            {
                EveryoneClientCore.LogWarning("Exception setting up Unity log listener, make sure Unity libraries have been unstripped!");
                EveryoneClientCore.Log(ex);
            }
        }

        private void Application_logMessageReceived(string condition, string stackTrace, LogType type)
        {
            EveryoneClientCore.Log($"[Unity] [{type}] {condition}\n{stackTrace}");
        }
    }
}

#endif
