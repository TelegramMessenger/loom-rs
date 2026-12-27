using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Linq;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Threading;
using System.Threading.Tasks;
using Loom.Uia;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Automation.Provider;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;

namespace Loom
{
    internal sealed partial class Check
    {
        private const uint NoIndex = uint.MaxValue;
        private const int Gone = unchecked((int)0x80040201);

        private const uint Press = 1, MenuFlag = 2, ToggleFlag = 4, On = 8, Selectable = 16, Selected = 32, Focusable = 64, Disabled = 128, HasValue = 256, Mixed = 512;

        private enum Role : uint { Group, Text, Heading, Image, Link, Button, CheckBox, RadioButton, Switch, Slider, Progress, Tab, List, Row, Field, Content, ComboBox }

        [StructLayout(LayoutKind.Sequential)]
        private unsafe struct NativeSpoken
        {
            public ulong Item;
            public uint Part, Parent, End, Role, Flags;
            public LoomString Label, ValueText, Help;
            public double Value, Min, Max, Step;
            public ulong Place, Places;
            public LoomString* Actions;
            public nuint ActionCount;
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct ViewPoint
        {
            public double X, Y;
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct ClientPoint
        {
            public int X, Y;
        }

        [DllImport("loom_presenter")]
        private static extern unsafe nuint loom_presenter_spoken(nint presenter, NativeSpoken** spoken, ulong* focused, uint* part);

        [DllImport("loom_presenter")]
        [return: MarshalAs(UnmanagedType.U1)]
        private static extern unsafe bool loom_view_corners(nint view, double now, ulong item, double* corners);

        [DllImport("loom_presenter")]
        private static extern ulong loom_view_at(nint view, double now, ViewPoint point);

        [DllImport("user32.dll")]
        private static extern bool ClientToScreen(nint window, ref ClientPoint point);

        [DllImport("user32.dll")]
        private static extern nint GetForegroundWindow();

        [DllImport("user32.dll")]
        private static extern bool SetWindowPos(nint window, nint after, int x, int y, int width, int height, uint flags);

        private sealed class Entry
        {
            public ulong Item;
            public uint Part, Parent, End, Flags;
            public Role Role;
            public string Label, ValueText, Help;
            public double Value, Min, Max, Step;
            public ulong Place, Places;
            public string[] Actions;
            public double Left, Top, Right, Bottom;
            public bool Placed;

            public (ulong, uint) Key => (Item, Part);

            public bool Guest => Role is Role.Field or Role.Content;

            public string Name => $"{Role} \"{Label}\"";
        }

        private sealed class Described
        {
            public readonly List<Entry> Entries = new();
            public ulong Focused;
            public uint FocusedPart;
            public object View;
        }

        private IUIAutomation _uia;
        private IUIAutomationTreeWalker _walker;
        private IUIAutomationElement _page;
        private Dictionary<(ulong, uint), IUIAutomationElement> _elements = new();
        private nint _windowHandle;
        private string _switchType;
        private Listener _heard;
        private int _wrongs;

        public void Access()
        {
            _windowHandle = Ui(() => WinRT.Interop.WindowNative.GetWindowHandle(_window));
            SetWindowPos(_windowHandle, -1, 0, 0, 0, 0, 0x0001 | 0x0002 | 0x0010);
            Thread.Sleep(500);
            Right("nothing is described before a client asks", Describe().Entries.Count == 0, $"{Describe().Entries.Count} entries");

            _uia = Client.Make();
            _walker = _uia.RawViewWalker();
            FindPage();
            Right("the page has a peer of its own", _page != null, "no element with the class LoomPage");
            if (_page == null)
            {
                return;
            }

            Kids(_page);
            Thread.Sleep(300);
            var first = Describe();
            Right("asking for the page's children describes it", first.Entries.Count > 0, "spoken is still empty");

            _heard = new Listener();
            _uia.AddFocusChangedEventHandler(0, Client.Pointer<IUIAutomationFocusChangedEventHandler>(_heard));
            _uia.AddPropertyChangedEventHandlerNativeArray(_page, Ids.Subtree, 0, Client.Pointer<IUIAutomationPropertyChangedEventHandler>(_heard),
                [Ids.Name, Ids.HelpText, Ids.ToggleState, Ids.IsSelected, Ids.RangeValue, Ids.Value, Ids.IsEnabled, Ids.IsKeyboardFocusable], 8);
            _uia.AddStructureChangedEventHandler(_page, Ids.Subtree, 0, Client.Pointer<IUIAutomationStructureChangedEventHandler>(_heard));

            LongList();
            Pages();
            Focusing();
            Menus();
            Borrowed();
            Removed();

            _uia.RemoveAllEventHandlers();
            Asked();
            Pressed();
            _uia.RemoveAllEventHandlers();
        }

        private void Pages()
        {
            foreach (var (name, open) in Openers())
            {
                _wrongs = 0;
                Ui(open);
                Thread.Sleep(600);
                FindPage();
                var described = Walk(name);
                Points(name, described);
                Actions(name, open, described);
            }
        }

        private IEnumerable<(string Name, Action Open)> Openers()
        {
            yield return ("access", () => _window.Open("Pages/access.loom"));
            yield return ("trial", () => _window.Open("Pages/trial.loom"));
            yield return ("controls", () => _window.Open("Pages/controls.loom"));
            yield return ("fields", () => _window.Open("Pages/fields.loom"));
            yield return ("contents", () => _window.Open("Pages/contents.loom"));
            yield return ("elements", () => _window.Open("Pages/elements.loom"));
            yield return ("rows", () => _window.Open("Views/Rows.loom"));
            yield return ("exceptions", () => _window.OpenScope(_window.Settings.Scopes[0]));
            yield return ("settings", () => _window.OpenSettings());
        }

        private unsafe Described Describe() => Ui(() =>
        {
            var described = new Described();
            var presenter = _window.Presenter;
            if (presenter?.View is not { IsOpen: true } view)
            {
                return described;
            }

            described.View = view;
            NativeSpoken* spoken;
            ulong focused;
            uint part;
            var count = (int)loom_presenter_spoken(presenter.Handle, &spoken, &focused, &part);
            described.Focused = focused;
            described.FocusedPart = part;
            var handle = (nint)typeof(LoomView).GetField("_view", BindingFlags.NonPublic | BindingFlags.Instance).GetValue(view);
            var element = presenter.Element;
            var to = element.TransformToVisual(null);
            var scale = element.XamlRoot.RasterizationScale;
            var origin = new ClientPoint();
            ClientToScreen(_windowHandle, ref origin);
            var now = Stopwatch.GetTimestamp() / (double)Stopwatch.Frequency;
            var corners = stackalloc double[8];
            for (int i = 0; i < count; i++)
            {
                var s = spoken[i];
                var entry = new Entry
                {
                    Item = s.Item,
                    Part = s.Part,
                    Parent = s.Parent,
                    End = s.End,
                    Role = (Role)s.Role,
                    Flags = s.Flags,
                    Label = s.Label.ToString(),
                    ValueText = s.ValueText.ToString(),
                    Help = s.Help.ToString(),
                    Value = s.Value,
                    Min = s.Min,
                    Max = s.Max,
                    Step = s.Step,
                    Place = s.Place,
                    Places = s.Places,
                    Actions = Enumerable.Range(0, (int)s.ActionCount).Select(k => s.Actions[k].ToString()).ToArray(),
                };
                if (loom_view_corners(handle, now, s.Item, corners))
                {
                    entry.Placed = true;
                    entry.Left = entry.Top = double.MaxValue;
                    entry.Right = entry.Bottom = double.MinValue;
                    for (int k = 0; k < 4; k++)
                    {
                        var at = to.TransformPoint(new Windows.Foundation.Point(corners[2 * k], corners[2 * k + 1]));
                        double x = origin.X + at.X * scale, y = origin.Y + at.Y * scale;
                        entry.Left = Math.Min(entry.Left, x);
                        entry.Top = Math.Min(entry.Top, y);
                        entry.Right = Math.Max(entry.Right, x);
                        entry.Bottom = Math.Max(entry.Bottom, y);
                    }
                }

                described.Entries.Add(entry);
            }

            for (int i = 0; i < count; i++)
            {
                var label = spoken[i].Label.ToString();
                if (label != described.Entries[i].Label)
                {
                    Log($"  SPOKEN CHANGED under loom_view_corners: \"{described.Entries[i].Label}\" is now \"{label}\"");
                }
            }

            return described;
        });

        private T AskAgain<T>(Func<T> ask)
        {
            for (int tries = 1; ; tries++)
            {
                try
                {
                    return ask();
                }
                catch (COMException e) when (e.HResult == Gone && tries < 5)
                {
                    Log($"  an element is gone, asked {tries} times");
                    Thread.Sleep(200);
                }
            }
        }

        private void FindPage() => _page = AskAgain(PageUnderTheWindow);

        private IUIAutomationElement PageUnderTheWindow()
        {
            IUIAutomationElement page = null;
            var root = _uia.ElementFromHandle(_windowHandle);
            var stack = new Stack<IUIAutomationElement>();
            stack.Push(root);
            while (stack.Count > 0)
            {
                var element = stack.Pop();
                var type = element.GetCurrentPropertyValue(Ids.ClassName) as string;
                if (type == "LoomPage")
                {
                    page = element;
                    continue;
                }

                if (type == "ToggleSwitch" && _switchType == null)
                {
                    _switchType = element.GetCurrentPropertyValue(Ids.LocalizedControlType) as string;
                }

                foreach (var kid in Kids(element))
                {
                    stack.Push(kid);
                }
            }

            return page;
        }

        private string NameOfFocus() => AskAgain(() => _uia.GetFocusedElement()?.GetCurrentPropertyValue(Ids.Name) as string);

        private List<IUIAutomationElement> Kids(IUIAutomationElement of)
        {
            var kids = new List<IUIAutomationElement>();
            for (var kid = _walker.GetFirstChildElement(of); kid != null; kid = _walker.GetNextSiblingElement(kid))
            {
                kids.Add(kid);
            }

            return kids;
        }

        private void Wrong(string page, string what)
        {
            if (++_wrongs <= 40)
            {
                Right($"{page}: {what}", false, "");
            }
            else
            {
                _failed++;
            }
        }

        private Described Walk(string page, bool quiet = false)
        {
            Kids(_page);
            var described = Describe();
            _elements = new();
            var before = _wrongs;
            Compare(page, described, NoIndex, _page, quiet);
            if (!quiet)
            {
                Right($"{page}: the tree matches spoken, {described.Entries.Count} entries", _wrongs == before, "see above");
                if (_wrongs != before || page is "settings" or "exceptions")
                {
                    foreach (var entry in described.Entries.Take(24))
                    {
                        Log($"    {entry.Name} value \"{entry.ValueText}\" help \"{entry.Help}\" place {entry.Place}/{entry.Places} parent {(int)entry.Parent} end {entry.End} flags {entry.Flags}");
                    }
                }
            }

            return described;
        }

        private void Compare(string page, Described described, uint index, IUIAutomationElement parent, bool quiet)
        {
            var entries = described.Entries;
            uint first = index == NoIndex ? 0 : index + 1;
            uint end = index == NoIndex ? (uint)entries.Count : entries[(int)index].End;
            var expected = new List<int>();
            for (var i = first; i < end; i = entries[(int)i].End)
            {
                expected.Add((int)i);
            }

            var kids = Kids(parent);
            for (int k = 0; k < expected.Count; k++)
            {
                var entry = entries[expected[k]];
                if (entry.Role == Role.Content && entry.Label.Length == 0 && !Ui(() => _window.Contents.Has(entry.Item)))
                {
                    expected.RemoveAt(k--);
                }
            }

            if (kids.Count != expected.Count && !quiet)
            {
                var names = string.Join(", ", kids.Select(x => x.GetCurrentPropertyValue(Ids.Name) as string));
                var said = string.Join(", ", expected.Select(x => entries[x].Label));
                Wrong(page, $"under {(index == NoIndex ? "the page" : entries[(int)index].Name)} UI Automation has [{names}], spoken [{said}]");
            }

            for (int k = 0; k < Math.Min(kids.Count, expected.Count); k++)
            {
                var entry = entries[expected[k]];
                var element = kids[k];
                _elements[entry.Key] = element;
                if (!quiet)
                {
                    Same(page, entry, element);
                    var up = _walker.GetParentElement(element);
                    if (up == null || _uia.CompareElements(up, parent) == 0)
                    {
                        Wrong(page, $"{entry.Name}'s parent isn't the element it is under");
                    }
                }

                if (!entry.Guest)
                {
                    Compare(page, described, (uint)expected[k], element, quiet);
                }
            }
        }

        private static bool Over(IUIAutomationElement element, Entry entry) =>
            entry.Placed && element.GetCurrentPropertyValue(Ids.Bounds) is double[] { Length: 4 } box
                && (element.GetCurrentPropertyValue(Ids.IsOffscreen) is true
                    || box[0] >= entry.Left - 4 && box[1] >= entry.Top - 4 && box[0] + box[2] <= entry.Right + 4 && box[1] + box[3] <= entry.Bottom + 4);

        private static int TypeOf(Role role) => role switch
        {
            Role.Text or Role.Heading => Ids.Text,
            Role.Image => Ids.Image,
            Role.Link => Ids.Hyperlink,
            Role.Button or Role.Switch => Ids.Button,
            Role.CheckBox => Ids.CheckBox,
            Role.RadioButton => Ids.RadioButton,
            Role.Slider => Ids.Slider,
            Role.Progress => Ids.ProgressBar,
            Role.Tab => Ids.TabItem,
            Role.List => Ids.List,
            Role.Row => Ids.ListItem,
            Role.Field => Ids.Edit,
            Role.ComboBox => Ids.ComboBox,
            _ => Ids.Group,
        };

        private void Same(string page, Entry entry, IUIAutomationElement element)
        {
            void Is(string what, object have, object want)
            {
                if (!Equals(have, want))
                {
                    Wrong(page, $"{entry.Name}: {what} is {have ?? "null"}, not {want}");
                }
            }

            object Get(int property) => element.GetCurrentPropertyValue(property);

            if (entry.Guest)
            {
                if (!Over(element, entry))
                {
                    Wrong(page, $"{entry.Name}: its element isn't where it is");
                }

                return;
            }

            Is("the control type", Get(Ids.ControlType), TypeOf(entry.Role));
            Is("the name", Get(Ids.Name), entry.Label);

            Is("the help", Get(Ids.HelpText), entry.Help);
            Is("IsEnabled", Get(Ids.IsEnabled), (entry.Flags & Disabled) == 0);
            Is("IsKeyboardFocusable", Get(Ids.IsKeyboardFocusable), (entry.Flags & Focusable) != 0);
            Is("the heading level", Get(Ids.HeadingLevel), entry.Role == Role.Heading ? Ids.Heading2 : Ids.HeadingNone);
            if (entry.Place > 0)
            {
                Is("the place", Get(Ids.PositionInSet), (int)entry.Place);
                Is("the places", Get(Ids.SizeOfSet), (int)entry.Places);
            }

            if (entry.Role == Role.Switch)
            {
                Is("the localized type", Get(Ids.LocalizedControlType), _switchType);
            }

            bool invokes = (entry.Flags & Press) != 0 && (entry.Flags & (ToggleFlag | Selectable)) == 0;
            Is("Invoke", Get(Ids.IsInvokeAvailable), invokes);
            Is("Toggle", Get(Ids.IsToggleAvailable), (entry.Flags & ToggleFlag) != 0);
            Is("SelectionItem", Get(Ids.IsSelectionItemAvailable), (entry.Flags & Selectable) != 0);
            Is("RangeValue", Get(Ids.IsRangeValueAvailable), (entry.Flags & HasValue) != 0);
            Is("Value", Get(Ids.IsValueAvailable), (entry.Flags & HasValue) == 0 && entry.ValueText.Length > 0);
            Is("ScrollItem", Get(Ids.IsScrollItemAvailable), true);
            if ((entry.Flags & ToggleFlag) != 0)
            {
                Is("the toggle state", Get(Ids.ToggleState), (entry.Flags & Mixed) != 0 ? 2 : (entry.Flags & On) != 0 ? 1 : 0);
            }

            if ((entry.Flags & Selectable) != 0)
            {
                Is("IsSelected", Get(Ids.IsSelected), (entry.Flags & Selected) != 0);
            }

            if ((entry.Flags & HasValue) != 0)
            {
                Is("the value", Get(Ids.RangeValue), entry.Value);
                Is("the minimum", Get(Ids.RangeMinimum), entry.Min);
                Is("the maximum", Get(Ids.RangeMaximum), entry.Max);
                Is("read only", Get(Ids.RangeIsReadOnly), entry.Role != Role.Slider || (entry.Flags & Disabled) != 0);
            }
            else if (entry.ValueText.Length > 0)
            {
                Is("the value", Get(Ids.Value), entry.ValueText);
            }

            if (entry.Placed && Get(Ids.Bounds) is double[] { Length: 4 } bounds)
            {
                var off = Math.Max(Math.Max(Math.Abs(bounds[0] - entry.Left), Math.Abs(bounds[1] - entry.Top)),
                    Math.Max(Math.Abs(bounds[0] + bounds[2] - entry.Right), Math.Abs(bounds[1] + bounds[3] - entry.Bottom)));
                if (off > 1)
                {
                    Wrong(page, $"{entry.Name}: the rectangle is [{string.Join(", ", bounds.Select(x => x.ToString("0.#")))}], not [{entry.Left:0.#}, {entry.Top:0.#}, {entry.Right - entry.Left:0.#}, {entry.Bottom - entry.Top:0.#}]");
                }
            }
        }

        private (double X, double Y, double Width, double Height) Visible() => Ui(() =>
        {
            var element = _window.Presenter.Element;
            var at = element.TransformToVisual(null).TransformPoint(default);
            var scale = element.XamlRoot.RasterizationScale;
            var origin = new ClientPoint();
            ClientToScreen(_windowHandle, ref origin);
            return (origin.X + at.X * scale, origin.Y + at.Y * scale, element.ActualWidth * scale, element.ActualHeight * scale);
        });

        private void Points(string page, Described described)
        {
            var (x, y, width, height) = Visible();
            int tried = 0, found = 0;
            var missed = new List<string>();
            for (int i = 0; i < described.Entries.Count; i++)
            {
                var entry = described.Entries[i];
                bool leaf = entry.End == i + 1;
                if (!leaf || entry.Guest || entry.Part != NoIndex || !entry.Placed || !_elements.TryGetValue(entry.Key, out var element))
                {
                    continue;
                }

                if (element.GetCurrentPropertyValue(Ids.IsOffscreen) is true || element.GetCurrentPropertyValue(Ids.ClickablePoint) is not double[] { Length: 2 } point)
                {
                    continue;
                }

                double cx = point[0], cy = point[1];
                if (cx < x + 2 || cy < y + 2 || cx > x + width - 2 || cy > y + height - 2)
                {
                    continue;
                }

                tried++;
                var at = _uia.ElementFromPoint(new ScreenPoint { X = (int)Math.Round(cx), Y = (int)Math.Round(cy) });
                if (at != null && _uia.CompareElements(at, element) != 0)
                {
                    found++;
                }
                else
                {
                    var mine = at?.GetCurrentPropertyValue(Ids.ProcessId) is int id && id == Environment.ProcessId;
                    missed.Add(mine
                        ? $"{entry.Name} {entry.Item} at {EngineAt(cx, cy)} found {at.GetCurrentPropertyValue(Ids.ControlType)} \"{at.GetCurrentPropertyValue(Ids.Name)}\" {at.GetCurrentPropertyValue(Ids.ClassName)}"
                        : $"{entry.Name} found another app's window");
                }
            }

            Right($"{page}: a point finds its entry, {found} of {tried}", found == tried, string.Join("; ", missed.Take(8)));
        }

        private ulong EngineAt(double x, double y) => Ui(() =>
        {
            var presenter = _window.Presenter;
            var handle = (nint)typeof(LoomView).GetField("_view", BindingFlags.NonPublic | BindingFlags.Instance).GetValue(presenter.View);
            var element = presenter.Element;
            var scale = element.XamlRoot.RasterizationScale;
            var origin = new ClientPoint();
            ClientToScreen(_windowHandle, ref origin);
            var at = element.TransformToVisual(null).Inverse.TransformPoint(new Windows.Foundation.Point((x - origin.X) / scale, (y - origin.Y) / scale));
            return loom_view_at(handle, Stopwatch.GetTimestamp() / (double)Stopwatch.Frequency, new ViewPoint { X = at.X, Y = at.Y });
        });

        private bool Ours() => GetForegroundWindow() == _windowHandle;

        private void Next() => Ui(() =>
        {
            FocusManager.TryMoveFocus(FocusNavigationDirection.Next, new FindNextElementOptions { SearchRoot = _window.Root.XamlRoot.Content });
        });

        private IUIAutomationElement ElementOfFocus(Described described)
        {
            if (_elements.TryGetValue((described.Focused, described.FocusedPart), out var element))
            {
                return element;
            }

            var entry = described.Entries.FirstOrDefault(x => x.Item == described.Focused);
            return entry != null ? _elements.GetValueOrDefault(entry.Key) : null;
        }

        private bool IsFocus(IUIAutomationElement element)
        {
            if (element == null)
            {
                return false;
            }

            if (!Ours())
            {
                return element.GetCurrentPropertyValue(Ids.HasKeyboardFocus) is true;
            }

            return AskAgain(() =>
            {
                var focused = _uia.GetFocusedElement();
                return focused != null && _uia.CompareElements(focused, element) != 0;
            });
        }

        private bool Told(IUIAutomationElement element)
        {
            var id = element?.GetRuntimeId();
            Thread.Sleep(300);
            lock (_heard)
            {
                return id != null && _heard.Focuses.Any(x => x.SequenceEqual(id));
            }
        }

        private bool ToldEvenly()
        {
            lock (_heard)
            {
                var times = _heard.Focuses.GroupBy(x => string.Join(".", x)).Select(x => x.Count()).ToList();
                return times.Count > 1 && times.Max() == times.Min();
            }
        }

        private string Focuses()
        {
            lock (_heard)
            {
                return string.Join(", ", _heard.Focuses.Select(x => string.Join(".", x)));
            }
        }

        private void Focusing()
        {
            Ui(() => _window.Open("Pages/access.loom"));
            Thread.Sleep(600);
            FindPage();
            Walk("focus", true);
            Ui(() => _window.Before.Focus(FocusState.Programmatic));
            Thread.Sleep(200);
            _heard.Clear();
            var described = Walk("focus", true);
            _input.Key(9);
            _input.Key(9);
            Thread.Sleep(300);
            described = Walk("focus", true);
            var element = ElementOfFocus(described);
            Right("Tab brings the engine's focus", described.Focused != 0 && element != null, $"focused {described.Focused}");
            Right("UI Automation's focus is the engine's", IsFocus(element), NameOfFocus() ?? "nothing");
            Right("the entry says it has focus", element != null && element.GetCurrentPropertyValue(Ids.HasKeyboardFocus) is true, "it doesn't");
            Right("a focus event comes for it", Told(element), "none did");
            Right("XAML's focus stays on the keys", Focused() is UserControl, Focused()?.ToString());

            _heard.Clear();
            _input.Key(9);
            Thread.Sleep(300);
            var next = Walk("focus", true);
            var moved = ElementOfFocus(next);
            Right("Tab moves it on", next.Focused != described.Focused && IsFocus(moved), $"focused {next.Focused}");
            Right("a focus event comes for the next", Told(moved), "none did");

            var pressed = next.Entries.First(x => x.Label == "Press");
            var (left, top) = _input.Screen(0, 0);
            void Press()
            {
                _heard.Clear();
                Ui(() => _window.Before.Focus(FocusState.Programmatic));
                _input.Click(((pressed.Left + pressed.Right) / 2 - left) / _input.Scale, ((pressed.Top + pressed.Bottom) / 2 - top) / _input.Scale);
            }

            Press();
            var clicked = Walk("focus", true);
            Right("a click brings the page's focus", clicked.Focused == pressed.Item, $"focused {clicked.Focused}");
            Right("and UI Automation's", IsFocus(ElementOfFocus(clicked)), "it doesn't");
            Right("a focus event comes for what was clicked", Told(ElementOfFocus(clicked)), "none did");
            var uneven = new List<string>();
            for (int i = 0; i < 10; i++)
            {
                Press();
                Thread.Sleep(300);
                if (!ToldEvenly())
                {
                    uneven.Add(Focuses());
                }
            }

            Right("each of ten clicks is told as often as a XAML button's", uneven.Count == 0, $"{uneven.Count} weren't: {string.Join(" and ", uneven)}");

            double Place() => Walk("focus", true).Entries.First(x => x.Label == "Sending").Top;
            var line = Ui(() => _window.Presenter.Element.ActualHeight) * 0.15 * _input.Scale;
            var place = Place();
            _input.Key(0x28);
            Thread.Sleep(600);
            var scrolled = place - Place();
            Right("Down scrolls the page as far as XAML does", Math.Abs(scrolled - line) < 2, $"{scrolled}, not {line}");
            _input.Key(0x26);
            Thread.Sleep(600);
            Right("Up scrolls it back", Math.Abs(place - Place()) < 2, $"{place - Place()}");

            var now = Walk("focus", true);
            var target = now.Entries.LastOrDefault(x => (x.Flags & Focusable) != 0 && x.Key != (now.Focused, now.FocusedPart) && x.Role == Role.Row);
            if (target != null && _elements.TryGetValue(target.Key, out var row))
            {
                _heard.Clear();
                row.SetFocus();
                Thread.Sleep(300);
                var after = Walk("focus", true);
                Right("a reader's focus moves the page's", (after.Focused, after.FocusedPart) == target.Key, $"focused {after.Focused}, not {target.Item}");
                Right("and UI Automation's", IsFocus(_elements.GetValueOrDefault(target.Key)), "it doesn't");
                Right("a focus event comes for it", Told(_elements.GetValueOrDefault(target.Key)), "none did");
                Right("XAML's focus is on the keys", Focused() is UserControl, Focused()?.ToString());
            }
            else
            {
                Right("a row to focus", false, "none");
            }

            Ui(() => _window.Open("Pages/fields.loom"));
            Thread.Sleep(600);
            FindPage();
            var fields = Walk("fields", true);
            var field = fields.Entries.FirstOrDefault(x => x.Role == Role.Field);
            if (field != null && _elements.TryGetValue(field.Key, out var box))
            {
                Right("a field is its box", box.GetCurrentPropertyValue(Ids.ClassName) is "TextBox" or "PasswordBox" or "RichEditBox", box.GetCurrentPropertyValue(Ids.ClassName) as string);
                box.SetFocus();
                Thread.Sleep(400);
                Right("a reader's focus on a field is the box's", IsFocus(box), "it isn't");
                var up = _walker.GetParentElement(box);
                var parent = field.Parent == NoIndex ? _page : _elements.GetValueOrDefault(fields.Entries[(int)field.Parent].Key);
                Right("the focused box's parent is the field's", up != null && parent != null && _uia.CompareElements(up, parent) != 0, (up?.GetCurrentPropertyValue(Ids.Name) as string) ?? "nothing");
            }
            else
            {
                Right("the fields page has a field", false, "none");
            }
        }

        private void Menus()
        {
            Ui(() => _window.Open("Pages/access.loom"));
            Thread.Sleep(600);
            FindPage();
            var described = Walk("menus", true);
            var chat = described.Entries.FirstOrDefault(x => x.Actions.Length > 0 && (x.Flags & Focusable) != 0);
            if (chat == null || !_elements.TryGetValue(chat.Key, out var element))
            {
                Right("the access page has actions", false, "none");
                return;
            }

            Ui(() => _window.After.Focus(FocusState.Programmatic));
            Thread.Sleep(200);
            element.SetFocus();
            Thread.Sleep(300);
            var focused = Describe();
            Right("a reader can focus the item with actions", (focused.Focused, focused.FocusedPart) == chat.Key, $"focused {focused.Focused}");
            Client.ShowContextMenu(element);
            Thread.Sleep(500);
            var items = MenuItems();
            Right("a reader's menu opens the actions", items.SequenceEqual(chat.Actions), $"[{string.Join(", ", items)}]");
            CloseMenus();
            element.SetFocus();
            Thread.Sleep(300);
            _input.Key(0x5d);
            Thread.Sleep(500);
            items = MenuItems();
            Right("the menu key opens the actions", items.SequenceEqual(chat.Actions), $"[{string.Join(", ", items)}]");
            CloseMenus();
        }

        private void Borrowed()
        {
            Ui(() => _window.Open("Pages/elements.loom"));
            Thread.Sleep(600);
            FindPage();
            var guests = Walk("elements", true).Entries.Where(x => x.Role == Role.Content && x.Actions.Length == 2).ToList();
            Right("two of the app's elements have two actions", guests.Count == 2, $"{guests.Count} have");
            foreach (var entry in guests)
            {
                var what = $"an element with [{string.Join(", ", entry.Actions)}]";
                var button = Ui(() => _window.Contents.ElementOf(entry.Item));
                void Opens(string how, Action ask, string[] expected)
                {
                    Ui(() => button.Focus(FocusState.Keyboard));
                    Thread.Sleep(200);
                    ask();
                    Thread.Sleep(500);
                    var items = MenuItems();
                    Right($"{how} on {what} opens [{string.Join(", ", expected)}]", items.SequenceEqual(expected), $"[{string.Join(", ", items)}]");
                    CloseMenus();
                }

                var ways = new (string, Action)[]
                {
                    ("a reader's menu", () => Client.ShowContextMenu(_elements[entry.Key])),
                    ("the menu key", () => _input.Key(0x5d)),
                    ("Shift+F10", () => _input.Key(0x10, 0x79))
                };
                foreach (var (how, ask) in ways)
                {
                    Opens(how, ask, entry.Actions);
                }

                Ui(() => button.ContextFlyout = new MenuFlyout { Items = { new MenuFlyoutItem { Text = "The app's" } } });
                foreach (var (how, ask) in ways)
                {
                    Opens($"with a menu of the app's, {how}", ask, ["The app's"]);
                }

                Ui(() => button.ContextFlyout = null);
                if (Fingers.Allowed)
                {
                    var (left, top) = _input.Screen(0, 0);
                    using var finger = new Fingers(_input, Fingers.Touch);
                    Opens("a held finger", () =>
                    {
                        finger.Down(((entry.Left + entry.Right) / 2 - left) / _input.Scale, ((entry.Top + entry.Bottom) / 2 - top) / _input.Scale);
                        finger.Hold(900);
                        finger.Up();
                    }, []);
                }
            }
        }

        private void CloseMenus()
        {
            Ui(() => { foreach (var popup in VisualTreeHelper.GetOpenPopupsForXamlRoot(_window.Root.XamlRoot)) popup.IsOpen = false; });
            Thread.Sleep(300);
        }

        private List<string> MenuItems() => Ui(() => VisualTreeHelper.GetOpenPopupsForXamlRoot(_window.Root.XamlRoot)
            .Select(x => x.Child).OfType<MenuFlyoutPresenter>().SelectMany(x => x.Items.OfType<MenuFlyoutItem>()).Select(x => x.Text).ToList());

        private bool CloseTitles() => Ui(() =>
        {
            var titles = VisualTreeHelper.GetOpenPopupsForXamlRoot(_window.Root.XamlRoot).Where(x => x.Child is Border).ToList();
            titles.ForEach(x => x.IsOpen = false);
            return titles.Count > 0;
        });

        private bool Choose(int index) => Ui(() =>
        {
            var item = VisualTreeHelper.GetOpenPopupsForXamlRoot(_window.Root.XamlRoot).Select(x => x.Child).OfType<MenuFlyoutPresenter>()
                .SelectMany(x => x.Items.OfType<MenuFlyoutItem>()).ElementAtOrDefault(index);
            if (item == null)
            {
                return false;
            }

            var peer = FrameworkElementAutomationPeer.CreatePeerForElement(item);
            (peer.GetPattern(PatternInterface.Invoke) as IInvokeProvider)?.Invoke();
            return true;
        });

        private IEnumerable<(string What, Action<IUIAutomationElement> Act, int Index)> Acts(Entry entry)
        {
            var flags = entry.Flags;
            if ((flags & Disabled) != 0)
            {
                yield break;
            }

            if ((flags & ToggleFlag) != 0)
            {
                yield return ("toggle", x => ((IUIAutomationTogglePattern)x.GetCurrentPattern(Ids.Toggle)).Toggle(), -1);
            }
            else if ((flags & Selectable) != 0)
            {
                if ((flags & Selected) == 0)
                {
                    yield return ("select", x => ((IUIAutomationSelectionItemPattern)x.GetCurrentPattern(Ids.SelectionItem)).Select(), -1);
                }
            }
            else if ((flags & Press) != 0)
            {
                yield return ("invoke", x => ((IUIAutomationInvokePattern)x.GetCurrentPattern(Ids.Invoke)).Invoke(), -1);
            }

            if ((flags & HasValue) != 0 && entry.Role == Role.Slider)
            {
                var to = entry.Value == entry.Max ? entry.Min : entry.Max;
                yield return ($"set to {to}", x => ((IUIAutomationRangeValuePattern)x.GetCurrentPattern(Ids.RangeValuePattern)).SetValue(to), -1);
            }

            if ((flags & MenuFlag) != 0)
            {
                yield return ("menu", Client.ShowContextMenu, -1);
            }
            else
            {
                for (int i = 0; i < entry.Actions.Length; i++)
                {
                    yield return ($"action {entry.Actions[i]}", Client.ShowContextMenu, i);
                }
            }
        }

        private bool Differs(Described before, Described after, out string what)
        {
            what = null;
            if (!ReferenceEquals(before.View, after.View))
            {
                what = "another page";
                return true;
            }

            if ((before.Focused, before.FocusedPart) != (after.Focused, after.FocusedPart))
            {
                what = "focus moved";
                return true;
            }

            var old = before.Entries.ToDictionary(x => x.Key);
            foreach (var entry in after.Entries)
            {
                if (!old.TryGetValue(entry.Key, out var was))
                {
                    what = $"{entry.Name} came";
                    return true;
                }

                if (was.Label != entry.Label || was.Flags != entry.Flags || was.Value != entry.Value || was.ValueText != entry.ValueText)
                {
                    what = $"{entry.Name} changed";
                    return true;
                }
            }

            if (after.Entries.Count != before.Entries.Count)
            {
                what = "an entry went";
                return true;
            }

            return false;
        }

        private void Events(string page, Described before, Described after)
        {
            if (!ReferenceEquals(before.View, after.View))
            {
                return;
            }

            Thread.Sleep(200);
            var old = before.Entries.ToDictionary(x => x.Key);
            List<(int[] Id, int Property, object Value)> heard;
            int structures;
            lock (_heard)
            {
                heard = _heard.Properties.ToList();
                structures = _heard.Structures.Count;
            }

            Log($"    heard {heard.Count} property events, {structures} structure events");

            bool Came(IUIAutomationElement element, int property)
            {
                var id = element.GetRuntimeId();
                return heard.Any(x => x.Property == property && x.Id.SequenceEqual(id));
            }

            foreach (var entry in after.Entries)
            {
                if (!old.TryGetValue(entry.Key, out var was) || !_elements.TryGetValue(entry.Key, out var element) || entry.Guest)
                {
                    continue;
                }

                if (was.Label != entry.Label && !Came(element, Ids.Name))
                {
                    Wrong(page, $"no Name event for {entry.Name}, was \"{was.Label}\"");
                }

                if (((was.Flags ^ entry.Flags) & (On | Mixed)) != 0 && !Came(element, Ids.ToggleState))
                {
                    Wrong(page, $"no ToggleState event for {entry.Name}");
                }

                if (((was.Flags ^ entry.Flags) & Selected) != 0 && !Came(element, Ids.IsSelected))
                {
                    Wrong(page, $"no IsSelected event for {entry.Name}");
                }

                if (((was.Flags ^ entry.Flags) & Disabled) != 0 && !Came(element, Ids.IsEnabled))
                {
                    Wrong(page, $"no IsEnabled event for {entry.Name}");
                }

                if ((entry.Flags & HasValue) != 0 && was.Value != entry.Value && !Came(element, Ids.RangeValue))
                {
                    Wrong(page, $"no value event for {entry.Name}");
                }
            }

            bool moved = after.Entries.Count != before.Entries.Count || after.Entries.Where(x => old.ContainsKey(x.Key)).Any(x => old[x.Key].Parent != x.Parent);
            if (moved && structures == 0)
            {
                Wrong(page, "no structure event for a change of children");
            }
        }

        private void Actions(string page, Action open, Described first)
        {
            int taken = 0, happened = 0;
            for (int i = 0; i < Math.Min(first.Entries.Count, 60); i++)
            {
                var wanted = first.Entries[i];
                Entry Now(Described now) => now.Entries.Find(x => x.Key == wanted.Key)
                    ?? (ReferenceEquals(now.View, first.View) || now.Entries.Count != first.Entries.Count ? null : now.Entries[i]);

                foreach (var (what, act, index) in Acts(wanted).ToList())
                {
                    var before = Walk(page, true);
                    var entry = Now(before);
                    if (entry == null || !entry.Actions.SequenceEqual(wanted.Actions))
                    {
                        Ui(open);
                        Thread.Sleep(500);
                        FindPage();
                        before = Walk(page, true);
                        entry = Now(before);
                    }

                    if (entry == null || !_elements.TryGetValue(entry.Key, out var element))
                    {
                        Log($"  {page}: {what} on {wanted.Role} \"{wanted.Name}\" is left out, the entry isn't there");
                        continue;
                    }

                    lock (_said)
                    {
                        _said.Clear();
                    }

                    _heard.Clear();
                    taken++;
                    try
                    {
                        act(element);
                    }
                    catch (Exception e)
                    {
                        Wrong(page, $"{what} on {entry.Name} failed: {e.Message}");
                        continue;
                    }

                    Thread.Sleep(350);
                    if (entry.Role == Role.ComboBox)
                    {
                        if (CloseTitles())
                        {
                            happened++;
                            Log($"  {page}: {what} on {entry.Name}: its titles opened");
                        }
                        else
                        {
                            Wrong(page, $"{what} on {entry.Name} opened no titles");
                        }

                        Thread.Sleep(350);
                        continue;
                    }

                    string change = null;
                    if (index >= 0)
                    {
                        var items = MenuItems();
                        if (items.Count == 0)
                        {
                            Thread.Sleep(1000);
                            items = MenuItems();
                            Log($"  {page}: the menu of {entry.Name} opened only after 1.35 s: [{string.Join(", ", items)}]");
                        }

                        if (!items.SequenceEqual(entry.Actions))
                        {
                            Wrong(page, $"the menu of {entry.Name} has [{string.Join(", ", items)}]");
                            continue;
                        }

                        Choose(index);
                        Thread.Sleep(350);
                    }

                    var heard = Heard();
                    var after = Walk(page, true);
                    if (heard.Count > 0 || Differs(before, after, out change))
                    {
                        happened++;
                        Log($"  {page}: {what} on {entry.Name}: {(heard.Count > 0 ? string.Join(", ", heard) : change)}");
                        Events(page, before, after);
                    }
                    else
                    {
                        Wrong(page, $"{what} on {entry.Name} did nothing");
                    }

                    if (!ReferenceEquals(after.View, before.View))
                    {
                        Ui(open);
                        Thread.Sleep(500);
                        FindPage();
                    }
                }
            }

            Right($"{page}: every action does something, {happened} of {taken}", happened == taken, "see above");
            Scrolls(page, open);
        }

        private void Scrolls(string page, Action open)
        {
            Ui(open);
            Thread.Sleep(500);
            FindPage();
            var described = Walk(page, true);
            var hidden = described.Entries.LastOrDefault(x => !x.Guest && _elements.ContainsKey(x.Key) && _elements[x.Key].GetCurrentPropertyValue(Ids.IsOffscreen) is true);
            if (hidden == null)
            {
                Log($"  {page}: everything is on screen");
                return;
            }

            var element = _elements[hidden.Key];
            ((IUIAutomationScrollItemPattern)element.GetCurrentPattern(Ids.ScrollItem)).ScrollIntoView();
            Thread.Sleep(900);
            Right($"{page}: scrolling {hidden.Name} into view brings it on screen", element.GetCurrentPropertyValue(Ids.IsOffscreen) is false, "it is still off screen");
        }

        private void Removed()
        {
            Ui(() => _window.Open("Pages/access.loom"));
            Thread.Sleep(600);
            FindPage();
            Walk("removed", true);
            var old = _elements.Values.First();
            Ui(() => _window.Open("Pages/controls.loom"));
            Thread.Sleep(600);
            int Code(Func<object> call)
            {
                try
                {
                    return call() == null ? 0 : 1;
                }
                catch (COMException e)
                {
                    return e.HResult;
                }
            }

            var codes = new[]
            {
                Code(() => old.GetCurrentPropertyValue(Ids.Name)),
                Code(() => old.GetCurrentPropertyValue(Ids.ControlType)),
                Code(() => old.GetCurrentPropertyValue(Ids.Bounds)),
                Code(() => old.GetCurrentPattern(Ids.ScrollItem)),
                Code(() => _walker.GetFirstChildElement(old)),
                Code(() => _walker.GetParentElement(old)),
            };
            var said = string.Join(", ", codes.Select(x => $"0x{x:x8}"));
            Right("an entry of a closed view is gone", codes.Take(3).All(x => x == Gone), said);
            Right("and gives nothing to do or walk to", codes.Skip(3).All(x => x == Gone || x == 0), said);
        }

        private bool Meanwhile(Action<Action> hook, Action cause, Action act)
        {
            using var began = new ManualResetEvent(false);
            using var done = new ManualResetEvent(false);
            bool waits = false;
            Ui(() => hook(() =>
            {
                hook(null);
                waits = true;
                began.Set();
                done.WaitOne(3000);
                waits = false;
            }));
            cause();
            bool came = began.WaitOne(3000);
            act();
            came &= waits;
            done.Set();
            Thread.Sleep(600);
            Ui(() => hook(null));
            return came;
        }

        private void Asked()
        {
            FindPage();
            var id = _page.GetRuntimeId();
            Ui(() => _window.Open("Pages/contents.loom"));
            Thread.Sleep(600);
            Right("a page that nobody asks about isn't described", Describe().Entries.Count == 0, $"{Describe().Entries.Count} entries");

            int questions = 0;
            int kids = 0;
            bool came = Meanwhile(x => _window.Contents.Making = x, () => Ui(() => _window.Open("Pages/contents.loom")), () =>
            {
                for (int i = 0; i < 5; i++)
                {
                    questions += _page.GetCurrentPropertyValue(Ids.ClassName) is "LoomPage" ? 1 : 0;
                    kids += Kids(_page).Count;
                }

                _heard.Clear();
                _uia.AddStructureChangedEventHandler(_page, Ids.Subtree, 0, Client.Pointer<IUIAutomationStructureChangedEventHandler>(_heard));
            });
            Right("a client asks 5 times while the app's content waits", came && questions == 5, $"{questions} answers, in time: {came}");
            Right("and finds an empty page", kids == 0, $"{kids} children");
            Right("the page is described after that", Describe().Entries.Count > 0, "spoken is still empty");
            bool told;
            lock (_heard)
            {
                told = _heard.Structures.Any(x => x.SequenceEqual(id));
            }

            Right("and the client hears of it", told, "no event for the page");
        }

        private void Pressed()
        {
            Ui(() => _window.Open("Pages/access.loom"));
            Thread.Sleep(600);
            FindPage();
            var entry = Walk("pressed", true).Entries.First(x => x.Label == "Press");
            var button = _elements[entry.Key];
            Ui(() => _window.Before.Focus(FocusState.Programmatic));
            Thread.Sleep(200);
            button.SetFocus();
            Thread.Sleep(300);
            lock (_said)
            {
                _said.Clear();
            }

            var view = Ui(() => (TestView)_window.Presenter.View);
            bool came = Meanwhile(x => view.Hearing = x, () => Task.Run(() => _input.Key(13)), () => ((IUIAutomationInvokePattern)button.GetCurrentPattern(Ids.Invoke)).Invoke());
            Right("a client presses while the app hears of another press", came, "not in time");
            Right("and the app hears both, whole and in order", Heard().SequenceEqual(["press 1", "press 2"]), string.Join(", ", Heard()));
        }

        private void LongList()
        {
            var scope = _window.Settings.Scopes.First(x => x.Chats.Count >= 1000);
            Ui(() => _window.OpenScope(scope));
            Thread.Sleep(700);
            FindPage();
            var described = Walk("long list");
            var list = described.Entries.FindIndex(x => x.Role == Role.List);
            var rows = described.Entries.Where(x => x.Role == Role.Row).ToList();
            if (list < 0 || rows.Count == 0)
            {
                Right("the exceptions have a list of rows", false, $"{rows.Count} rows");
                return;
            }

            var clock = Stopwatch.StartNew();
            var row = _elements[rows[0].Key];
            int place = (int)row.GetCurrentPropertyValue(Ids.PositionInSet), size = 0, steps = 0, waits = 0;
            bool inOrder = place == 1;
            while (clock.Elapsed.TotalSeconds < 120)
            {
                var next = _walker.GetNextSiblingElement(row);
                if (next == null)
                {
                    if (++waits > 20)
                    {
                        break;
                    }

                    ((IUIAutomationScrollItemPattern)row.GetCurrentPattern(Ids.ScrollItem)).ScrollIntoView();
                    Thread.Sleep(150);
                    continue;
                }

                waits = 0;
                steps++;
                row = next;
                var at = (int)row.GetCurrentPropertyValue(Ids.PositionInSet);
                size = (int)row.GetCurrentPropertyValue(Ids.SizeOfSet);
                inOrder &= at == place + 1;
                place = at;
                if (place == size)
                {
                    break;
                }
            }

            Log($"  long list: {steps} rows in {clock.ElapsedMilliseconds} ms, at {place} of {size}");
            Right("reading down the long list reaches the last row", place == scope.Chats.Count && size == scope.Chats.Count, $"stopped at {place} of {size}");
            Right("and each row is the next", inOrder, "a row was skipped or repeated");
        }
    }

    [ComVisible(true), ClassInterface(ClassInterfaceType.None)]
    public sealed class Listener : IUIAutomationFocusChangedEventHandler, IUIAutomationPropertyChangedEventHandler, IUIAutomationStructureChangedEventHandler
    {
        public readonly List<(int[] Id, int Property, object Value)> Properties = new();
        public readonly List<int[]> Structures = new();
        public readonly List<int[]> Focuses = new();
        public List<string> Names;

        public void HandleFocusChangedEvent(IUIAutomationElement sender)
        {
            var id = IdOf(sender);
            var name = Names != null ? sender.GetCurrentPropertyValue(Ids.Name) as string : null;
            lock (this)
            {
                Focuses.Add(id);
                Names?.Add(name);
            }
        }

        public void HandlePropertyChangedEvent(IUIAutomationElement sender, int property, object value)
        {
            var id = IdOf(sender);
            lock (this)
            {
                Properties.Add((id, property, value));
            }
        }

        public void HandleStructureChangedEvent(IUIAutomationElement sender, int change, int[] runtimeId)
        {
            var id = IdOf(sender);
            lock (this)
            {
                Structures.Add(id);
            }
        }

        public void Clear()
        {
            lock (this)
            {
                Properties.Clear();
                Structures.Clear();
                Focuses.Clear();
                Names?.Clear();
            }
        }

        private static int[] IdOf(IUIAutomationElement element)
        {
            try
            {
                return element.GetRuntimeId();
            }
            catch (Exception)
            {
                return [];
            }
        }
    }
}
