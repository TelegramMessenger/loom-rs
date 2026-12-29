using System;
using System.Collections.Generic;
using System.Linq;
using System.Runtime.InteropServices;
using System.Threading;
using Microsoft.Graphics.Canvas;
using Microsoft.Graphics.Canvas.UI.Composition;
using Microsoft.UI.Composition;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Windows.Graphics.DirectX.Direct3D11;
using WinRT;

namespace Loom
{
    internal sealed unsafe class RemovableDevice
    {
        private const int CreateCommandQueue = 8;
        private const int RemoveDevice = 58;

        private static readonly Guid Device = new("189819f1-1db6-4b57-be54-1821339b85f7");
        private static readonly Guid RemovableByTheApp = new("8b4f173b-2fea-4b80-8f58-4307191ab95d");
        private static readonly Guid Queue = new("0ec870a6-5d7e-4c22-8cfc-5baae07616ed");
        private static readonly Guid Dxgi = new("54ec77fa-1377-44e6-8c32-88fd5f44c84c");

        private readonly nint _removable;

        public RemovableDevice()
        {
            nint twelve, queue, eleven;
            fixed (Guid* device = &Device, asked = &Queue)
            {
                Marshal.ThrowExceptionForHR(D3D12CreateDevice(0, 0xb000, device, &twelve));
                var direct = stackalloc int[4];
                Marshal.ThrowExceptionForHR(((delegate* unmanaged[Stdcall]<nint, int*, Guid*, nint*, int>)(*(void***)twelve)[CreateCommandQueue])(twelve, direct, asked, &queue));
            }

            Marshal.ThrowExceptionForHR(D3D11On12CreateDevice(twelve, 0x20, null, 0, &queue, 1, 0, &eleven, null, null));
            Marshal.ThrowExceptionForHR(Marshal.QueryInterface(eleven, in Dxgi, out var dxgi));
            Marshal.ThrowExceptionForHR(CreateDirect3D11DeviceFromDXGIDevice(dxgi, out var given));
            Marshal.ThrowExceptionForHR(Marshal.QueryInterface(twelve, in RemovableByTheApp, out _removable));
            Canvas = CanvasDevice.CreateFromDirect3D11Device(MarshalInterface<IDirect3DDevice>.FromAbi(given));
            foreach (var made in new[] { given, dxgi, eleven, queue, twelve })
            {
                Marshal.Release(made);
            }
        }

        public CanvasDevice Canvas { get; }

        public void Remove() => ((delegate* unmanaged[Stdcall]<nint, void>)(*(void***)_removable)[RemoveDevice])(_removable);

        [DllImport("d3d12.dll", ExactSpelling = true)]
        private static extern int D3D12CreateDevice(nint adapter, int level, Guid* kind, nint* device);

        [DllImport("d3d11.dll", ExactSpelling = true)]
        private static extern int D3D11On12CreateDevice(nint device, uint flags, int* levels, uint count, nint* queues, uint queueCount, uint node, nint* made, nint* context, int* level);

        [DllImport("d3d11.dll", ExactSpelling = true)]
        private static extern int CreateDirect3D11DeviceFromDXGIDevice(nint dxgi, out nint made);
    }

    internal sealed partial class Check
    {
        private const string NoDevice = "the app can't say which device";

        private static readonly List<int> _askedAt = new();
        private static RemovableDevice _device;
        private static CanvasDevice _canvas;
        private static CompositionGraphicsDevice _graphics;
        private static bool _hasDevice = true;
        private static bool _throws;

        public static void GiveDevice(string how)
        {
            _hasDevice = how != "none";
            if (how == "sample")
            {
                LoomView.GraphicsDevice = Sample;
                return;
            }

            LoomView.GraphicsDevice = () =>
            {
                _askedAt.Add(Environment.TickCount);
                if (_throws)
                {
                    throw new InvalidOperationException(NoDevice);
                }

                if (!_hasDevice)
                {
                    return null;
                }

                _device ??= new RemovableDevice();
                return _graphics ??= CanvasComposition.CreateCompositionGraphicsDevice(CompositionTarget.GetCompositorForCurrentThread(), _device.Canvas);
            };
        }

        private static CompositionGraphicsDevice Sample()
        {
            _askedAt.Add(Environment.TickCount);
            if (_canvas == null)
            {
                _device = new RemovableDevice();
                _canvas = _device.Canvas;
                _graphics = CanvasComposition.CreateCompositionGraphicsDevice(CompositionTarget.GetCompositorForCurrentThread(), _canvas);
            }
            else if (_canvas.IsDeviceLost())
            {
                _canvas = new CanvasDevice();
                CanvasComposition.SetCanvasDevice(_graphics, _canvas);
            }

            return _graphics;
        }

        private void Refused()
        {
            var page = Ui(() => LoomPage.Compile("Pages/losing.loom"));
            var gives = LoomView.GraphicsDevice;
            var said = Ui(() =>
            {
                LoomView.GraphicsDevice = () => CanvasComposition.CreateCompositionGraphicsDevice(new Compositor(), new CanvasDevice());
                var presenter = new LoomPresenter(_window.Loom);
                _window.Put(presenter.Element);
                presenter.Theme(false, Views.Look.Colors(false), Views.Look.Fonts);
                try
                {
                    presenter.Open(new TestView(page, null));
                    return "nothing";
                }
                catch (InvalidOperationException error)
                {
                    return error.Message;
                }
                finally
                {
                    _window.Root.Children.Remove(presenter.Element);
                    LoomView.GraphicsDevice = gives;
                }
            });
            Right("a device of another compositor is refused with the reason", said.Contains("another compositor"), said);
            Right("and a page opens on the right one after that", Ui(() =>
            {
                var presenter = new LoomPresenter(_window.Loom);
                _window.Put(presenter.Element);
                presenter.Theme(false, Views.Look.Colors(false), Views.Look.Fonts);
                presenter.Open(new TestView(page, null));
                return _askedAt.Count == 1;
            }), $"asked {Ui(() => _askedAt.Count)} times");
        }

        private void Inside()
        {
            const double Wide = 340;
            const double High = 420;
            var page = Ui(() => LoomPage.Compile("Pages/losing.loom"));
            var view = new TestView(page, null);
            var kept = (LoomView.Localize, LoomView.Glyph);
            string replaces = null;
            var left = 0;
            var asked = 0;
            void Asks(string place)
            {
                asked += replaces == place ? 1 : 0;
                if (replaces == place && left-- > 0)
                {
                    CanvasComposition.SetCanvasDevice(_graphics, new CanvasDevice());
                }
            }

            Ui(() =>
            {
                _window.Hide();
                LoomView.Localize = (key, count) => { Asks("words"); return "The words"; };
                LoomView.Glyph = name => { Asks("picture"); return new LoomGlyph("\uE001", null, 24); };
                var presenter = new LoomPresenter(_window.Loom);
                _window.Put(presenter.Element);
                presenter.Theme(false, Views.Look.Colors(false), Views.Look.Fonts);
                presenter.Open(view);
            });

            int[] Shown() => Pixels(0, 0, Wide, High).Select(x => x.ToArgb()).ToArray();
            void Show(long turn, bool on) => Ui(() => { view.Give("turn", turn); view.Give("on", on); });

            Thread.Sleep(1000);
            var off = Shown();
            Show(0, true);
            Right("the words and the picture come", Comes(() => !Shown().SequenceEqual(off)), "they don't");
            Thread.Sleep(500);
            var on = Shown();
            Shot("replaced-expected");
            foreach (var (place, turn) in new[] { ("words", 1), ("picture", 2) })
            {
                Show(turn, false);
                Right($"they go before the {place}", Comes(() => Shown().SequenceEqual(off)), "they don't");
                Ui(() => (replaces, left, asked) = (place, 3, 0));
                Show(turn, true);
                Right($"all is drawn after the {place} replaced the device", Comes(() => Shown().SequenceEqual(on)), "it isn't");
                Thread.Sleep(1200);
                Right($"and stays, the {place} asked for {Ui(() => asked)} times", Ui(() => asked > 0) && Shown().SequenceEqual(on), "it doesn't");
                Shot($"replaced-by-{place}");
                Ui(() => replaces = null);
            }

            Ui(() => (LoomView.Localize, LoomView.Glyph) = kept);
        }

        public void Losing(string how)
        {
            if (how is "refused" or "inside")
            {
                var check = how == "refused" ? new Action(Refused) : Inside;
                check();
                return;
            }

            const double Wide = 340;
            const double High = 420;
            var page = Ui(() => LoomPage.Compile("Pages/shared.loom"));
            LoomPresenter first = null, second = null;
            TestView left = null, right = null;
            TestView Made(string name) => new(page, null) { Starting = view => { view.Give("told", "all"); view.Give("name", name); } };

            Ui(() =>
            {
                _window.Hide();
                var side = new Grid { ColumnDefinitions = { new ColumnDefinition { Width = new(170) }, new ColumnDefinition { Width = new(170) } } };
                _window.Put(side);
                (first, second) = (new LoomPresenter(_window.Loom), new LoomPresenter(_window.Loom));
                foreach (var presenter in new[] { first, second })
                {
                    Grid.SetColumn(presenter.Element, side.Children.Count);
                    side.Children.Add(presenter.Element);
                    presenter.Theme(false, Views.Look.Colors(false), Views.Look.Fonts);
                }

                first.Open(left = Made("later"));
                second.Open(right = Made("later"));
            });

            int[] Shown() => Pixels(0, 0, Wide, High).Select(x => x.ToArgb()).ToArray();
            int Asked() => Ui(() => _askedAt.Count);
            void Names(string name) => Ui(() => { left.Give("name", name); right.Give("name", name); });

            Thread.Sleep(1000);
            var later = Shown();
            Shot("device");
            Right("the pages of a thread ask the app for its device once", Asked() == 1, $"{Asked()} times");
            Right("and they are drawn", later.Distinct().Count() > 20, $"{later.Distinct().Count()} colors");
            if (how == "none")
            {
                Thread.Sleep(1200);
                Right("an app without one isn't asked again", Asked() == 1, $"{Asked()} times");
                return;
            }

            Ui(() =>
            {
                using var other = new LoomWindow(new LoomLibraries());
                using var passing = new LoomPresenter(other);
                _window.Put(passing.Element);
                passing.Theme(false, Views.Look.Colors(false), Views.Look.Fonts);
                passing.Open(Made("gone"));
                _window.Root.UpdateLayout();
                _window.Root.Children.Remove(passing.Element);
            });
            Right("a window of another context isn't asked for a device", Asked() == 1, $"{Asked()} times");
            Names("now");
            Right("a change shows", Comes(() => !Shown().SequenceEqual(later)), "it doesn't");
            Thread.Sleep(500);
            var faults = new List<string>();
            LoomView.UnhandledException += (sender, e) => { faults.Add(e.Exception.Message); e.Handled = true; };
            if (how == "sample")
            {
                Ui(_device.Remove);
                Names("later");
                Right("the code from the manual brings the pages back", Comes(() => Shown().SequenceEqual(later)), "it doesn't");
                Right("on a new device", Ui(() => _canvas != _device.Canvas && !_canvas.IsDeviceLost()), "it is the old one");
                return;
            }

            var before = Asked();
            Ui(() =>
            {
                _device.Remove();
                _hasDevice = how != "late";
                _throws = how == "throws";
            });
            Right("the app's device is lost", _device.Canvas.IsDeviceLost(unchecked((int)0x887a0005)), "it is not");
            Names("later");
            Ui(() => second.Open(right = Made("later")));
            Thread.Sleep(1700);
            var asked = Asked() - before;
            Right("the app is asked every half second until it has a device", asked is 3 or 4, $"{asked} times in 1.7 s");
            Right("and hears of an exception in its function", faults.Count == (how == "throws" ? asked : 0) && faults.All(x => x == NoDevice), string.Join(" | ", faults));
            Shot("device-lost");
            Ui(() => (_hasDevice, _throws) = (true, false));
            var next = new CanvasDevice();
            if (how == "worker")
            {
                CanvasComposition.SetCanvasDevice(_graphics, next);
            }
            else
            {
                Ui(() => CanvasComposition.SetCanvasDevice(_graphics, next));
            }

            Right("both pages show all that changed meanwhile", Comes(() => Shown().SequenceEqual(later)), "they don't");
            Shot("device-back");
            Thread.Sleep(600);
            before = Asked();
            Thread.Sleep(1200);
            Right("and the app is left alone then", Asked() == before, $"{Asked() - before} times");
            Names("now");
            Right("and they still change", Comes(() => !Shown().SequenceEqual(later)), "they don't");
        }
    }
}
