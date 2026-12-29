using System;
using System.Text;

namespace Loom
{
    internal sealed unsafe class TestView : LoomView
    {
        private readonly LoomPage _page;
        private readonly ILoomContents _contents;

        public TestView(LoomPage page, ILoomContents contents)
        {
            _page = page;
            _contents = contents;
        }

        public event Action<string> Said;

        public event Action<string> UpdateFailed;

        public Action Hearing { get; set; }

        public string Watched { get; init; }

        public Action<TestView> Starting { get; init; }

        protected override LoomPage Page => _page;

        protected override ILoomContents Contents => _contents;

        public void Give(string name, string value) => Set(Encoding.UTF8.GetBytes(name), value);

        public void Give(string name, long value) => Set(Encoding.UTF8.GetBytes(name), value);

        public void Give(string name, bool value) => Set(Encoding.UTF8.GetBytes(name), value);

        public void Tell(string name, string value)
        {
            var said = Arena.String(value);
            var text = LoomValue.From(said);
            Send(Encoding.UTF8.GetBytes(name), &text, 1);
        }

        protected override void Watch()
        {
            if (Watched == null)
            {
                return;
            }

            var name = Encoding.UTF8.GetBytes(Watched);
            fixed (byte* data = name)
            {
                var watched = new LoomString { Data = data, Size = (nuint)name.Length };
                Watch(&watched, 1);
            }
        }

        protected override void Update() => Starting?.Invoke(this);

        protected override void OnUpdateFailed(LoomStatus status, string error) => UpdateFailed?.Invoke($"{status}: {error}");

        protected override void OnEvent(in LoomEvent e)
        {
            if (e.Kind is LoomEventKind.Named or LoomEventKind.State)
            {
                Hearing?.Invoke();

                var text = new StringBuilder(e.Name.ToString());
                for (nuint i = 0; i < e.ArgumentCount; i++)
                {
                    text.Append(' ').Append(e.Arguments[i]);
                }

                Said?.Invoke(text.ToString());
            }
        }
    }
}
