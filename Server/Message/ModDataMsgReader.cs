using LmpCommon.Message.Data;
using LmpCommon.Message.Interface;
using LmpCommon.Message.Server;
using Server.Client;
using Server.Context;
using Server.Message.Base;
using Server.Plugin;
using Server.Server;
using System;
using System.IO;
using System.Text;

namespace Server.Message
{
    public class ModDataMsgReader : ReaderBase
    {
        private const string LobbyModName = "vmp-lobby";
        private static readonly string ExpectedManifestHashFile =
            Path.Combine(ServerContext.ConfigDirectory, "VmpLobbyManifest.sha256");

        public override void HandleMessage(ClientStructure client, IClientMessageBase message)
        {
            var data = (ModMsgData)message.Data;
            if (string.Equals(data.ModName, LobbyModName, StringComparison.OrdinalIgnoreCase))
            {
                HandleLobbyMessage(client, data);
                return;
            }

            if (!client.LobbyReady)
            {
                MessageQueuer.SendConnectionEnd(client, "Lobby sync required before mod API messages");
                return;
            }

            if (data.Relay)
                MessageQueuer.RelayMessage<ModSrvMsg>(client, data);
            LmpModInterface.OnModMessageReceived(client, data.ModName, data.Data, data.NumBytes);
        }

        private static void HandleLobbyMessage(ClientStructure client, ModMsgData data)
        {
            var payload = Encoding.UTF8.GetString(data.Data, 0, data.NumBytes).Trim();
            if (!payload.StartsWith("hello|", StringComparison.OrdinalIgnoreCase))
            {
                SendLobbyReply(client, "reject|invalid-lobby-payload");
                MessageQueuer.SendConnectionEnd(client, "Invalid lobby payload");
                return;
            }

            var clientHash = payload.Substring("hello|".Length).Trim();
            if (string.IsNullOrWhiteSpace(clientHash))
            {
                SendLobbyReply(client, "reject|missing-manifest-hash");
                MessageQueuer.SendConnectionEnd(client, "Missing manifest hash");
                return;
            }

            var expectedHash = ReadExpectedHash();
            if (!string.IsNullOrEmpty(expectedHash) &&
                !string.Equals(clientHash, expectedHash, StringComparison.OrdinalIgnoreCase))
            {
                SendLobbyReply(client, "reject|manifest-hash-mismatch");
                MessageQueuer.SendConnectionEnd(client, "Manifest hash mismatch");
                return;
            }

            client.LobbyManifestHash = clientHash;
            client.LobbyReady = true;
            SendLobbyReply(client, $"ready|{clientHash}");
        }

        private static string ReadExpectedHash()
        {
            try
            {
                if (File.Exists(ExpectedManifestHashFile))
                {
                    return File.ReadAllText(ExpectedManifestHashFile).Trim();
                }
            }
            catch
            {
                //If we cannot read policy file, run permissive for rudimentary lobby.
            }

            return string.Empty;
        }

        private static void SendLobbyReply(ClientStructure client, string text)
        {
            var payload = Encoding.UTF8.GetBytes(text);
            var msgData = ServerContext.ServerMessageFactory.CreateNewMessageData<ModMsgData>();
            msgData.ModName = LobbyModName;
            msgData.Relay = false;
            msgData.Reliable = true;
            msgData.NumBytes = payload.Length;
            msgData.Data = payload;
            MessageQueuer.SendToClient<ModSrvMsg>(client, msgData);
        }
    }
}
