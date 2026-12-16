namespace Loom.Views
{
    [LoomPage("Notifications.loom")]
    public sealed partial class NotificationsLoom : LoomView<NotificationsViewModel>
    {
        private string Exceptions(NotificationsScope scope) => Strings.Get("Exception", scope.Chats.Count);
    }
}
