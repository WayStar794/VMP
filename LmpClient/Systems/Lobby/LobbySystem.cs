using LmpClient.Base;
using LmpClient.Events;
using LmpClient.Network;
using LmpClient.Systems.ModApi;
using LmpCommon.Message.Data;
using System;
using System.IO;
using System.Security.Cryptography;
using System.Text;

namespace LmpClient.Systems.Lobby
{
    public class LobbySystem : System<LobbySystem>
    {
        private const string LobbyModName = "vmp-lobby";
        private const string ManifestRelativePath = "GameData/VladMultiplayer/vmp-mod-manifest.json";

        private bool _requestSent;
        private bool _lobbySynced;
        private string _manifestHash = string.Empty;

        public override string SystemName { get; } = nameof(LobbySystem);

        public bool LobbySynced => _lobbySynced;

        public void StartLobbySync()
        {
            _requestSent = false;
            _lobbySynced = false;
            _manifestHash = ComputeManifestHash();
            SendLobbyHello();
        }

        protected override void OnEnabled()
        {
            base.OnEnabled();
            ModApiEvent.onModMessageReceived.Add(OnModMessageReceived);
        }

        protected override void OnDisabled()
        {
            base.OnDisabled();
            ModApiEvent.onModMessageReceived.Remove(OnModMessageReceived);
            _requestSent = false;
            _lobbySynced = false;
            _manifestHash = string.Empty;
        }

        private void SendLobbyHello()
        {
            if (_requestSent) return;

            var payload = Encoding.UTF8.GetBytes($"hello|{_manifestHash}");
            ModApiSystem.Singleton.SendModMessage(LobbyModName, payload, false);
            _requestSent = true;
        }

        private void OnModMessageReceived(string modName, byte[] payload)
        {
            if (!string.Equals(modName, LobbyModName, StringComparison.OrdinalIgnoreCase) || payload == null)
                return;

            var text = Encoding.UTF8.GetString(payload).Trim();
            if (text.StartsWith("ready|", StringComparison.OrdinalIgnoreCase))
            {
                _lobbySynced = true;
                LunaLog.Log($"[VMP]: Lobby sync complete. Manifest hash: {_manifestHash}");
            }
            else if (text.StartsWith("reject|", StringComparison.OrdinalIgnoreCase))
            {
                NetworkConnection.Disconnect($"[VMP]: Lobby rejected: {text.Substring("reject|".Length)}");
            }
        }

        private static string ComputeManifestHash()
        {
            try
            {
                var fullPath = Path.Combine(MainSystem.KspPath, ManifestRelativePath.Replace('/', Path.DirectorySeparatorChar));
                if (!File.Exists(fullPath))
                    return "missing";

                using (var stream = File.OpenRead(fullPath))
                using (var sha = SHA256.Create())
                {
                    return BytesToHex(sha.ComputeHash(stream));
                }
            }
            catch (Exception e)
            {
                LunaLog.LogWarning($"[VMP]: Failed to compute launcher manifest hash: {e.Message}");
                return "error";
            }
        }

        private static string BytesToHex(byte[] bytes)
        {
            var builder = new StringBuilder(bytes.Length * 2);
            for (var i = 0; i < bytes.Length; i++)
                builder.Append(bytes[i].ToString("x2"));
            return builder.ToString();
        }
    }
}
