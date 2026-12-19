namespace Loom.Views
{
    [LoomPage("Exceptions.loom")]
    public sealed partial class ExceptionsLoom : LoomView<NotificationsScope>
    {
        private void Write(NotificationsChat chat, ref ChatRow row)
        {
            row.Id = chat.Id;
            row.Title = chat.Title;
            row.IsMuted = chat.IsMuted;
        }
    }
}
