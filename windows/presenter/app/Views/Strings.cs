using System.Collections.Generic;

namespace Loom.Views
{
    internal static class Strings
    {
        private static readonly Dictionary<string, string> _strings = new()
        {
            ["InAppNotifications"] = "In-app notifications",
            ["InAppPreviewInfo"] = "Hover your cursor on a chat to preview the latest message.",
            ["InAppSounds"] = "In-App Sounds",
            ["InAppPreview"] = "In-App Preview",
            ["Events"] = "Events",
            ["ContactJoined"] = "Contact joined Telegram",
            ["PinnedMessages"] = "Pinned Messages",
            ["BadgeNumber"] = "Badge Counter",
            ["BadgeNumberMutedChats"] = "Include Muted Chats",
            ["BadgeNumberMutedChatsFolders"] = "Include Muted Chats in Folder Counters",
            ["BadgeNumberUnread"] = "Count Unread Messages",
            ["UndoAllCustom"] = "Undo all custom notification settings for your contacts, groups and channels.",
            ["ResetAllNotifications"] = "Reset All Notifications",
            ["NotificationsOn"] = "On",
            ["NotificationsOff"] = "Off"
        };

        public static string Get(string key, long? count) => _strings.GetValueOrDefault(key);
    }
}
