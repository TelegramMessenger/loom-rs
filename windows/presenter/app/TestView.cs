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

        public Action Hearing { get; set; }

        protected override LoomPage Page => _page;

        protected override ILoomContents Contents => _contents;

        protected override void OnEvent(in LoomEvent e)
        {
            if (e.Kind == LoomEventKind.Named)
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
