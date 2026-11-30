using System;

namespace EveryoneClient
{
    public interface IEveryoneLoader
    {
        string UnhollowedModulesFolder { get; }

        public void OnLogMessage(object message);
        public void OnLogWarning(object message);
        public void OnLogError(object message);
    }
}
