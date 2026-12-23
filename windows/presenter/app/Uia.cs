using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;

namespace Loom.Uia
{
    [StructLayout(LayoutKind.Sequential)]
    public struct ScreenPoint
    {
        public int X, Y;
    }

    [ComImport, Guid("30cbe57d-d9d0-452a-ab13-7ac5ac4825ee"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    public interface IUIAutomation
    {
        int CompareElements(IUIAutomationElement first, IUIAutomationElement second);
        void CompareRuntimeIds();
        IUIAutomationElement GetRootElement();
        IUIAutomationElement ElementFromHandle(nint window);
        IUIAutomationElement ElementFromPoint(ScreenPoint point);
        IUIAutomationElement GetFocusedElement();
        void GetRootElementBuildCache();
        void ElementFromHandleBuildCache();
        void ElementFromPointBuildCache();
        void GetFocusedElementBuildCache();
        void CreateTreeWalker();
        IUIAutomationTreeWalker ControlViewWalker();
        IUIAutomationTreeWalker ContentViewWalker();
        IUIAutomationTreeWalker RawViewWalker();
        void RawViewCondition();
        void ControlViewCondition();
        void ContentViewCondition();
        void CreateCacheRequest();
        void CreateTrueCondition();
        void CreateFalseCondition();
        void CreatePropertyCondition();
        void CreatePropertyConditionEx();
        void CreateAndCondition();
        void CreateAndConditionFromArray();
        void CreateAndConditionFromNativeArray();
        void CreateOrCondition();
        void CreateOrConditionFromArray();
        void CreateOrConditionFromNativeArray();
        void CreateNotCondition();
        void AddAutomationEventHandler(int eventId, IUIAutomationElement element, int scope, nint cache, nint handler);
        void RemoveAutomationEventHandler();
        void AddPropertyChangedEventHandlerNativeArray(IUIAutomationElement element, int scope, nint cache, nint handler, [MarshalAs(UnmanagedType.LPArray, SizeParamIndex = 5)] int[] properties, int count);
        void AddPropertyChangedEventHandler();
        void RemovePropertyChangedEventHandler();
        void AddStructureChangedEventHandler(IUIAutomationElement element, int scope, nint cache, nint handler);
        void RemoveStructureChangedEventHandler();
        void AddFocusChangedEventHandler(nint cache, nint handler);
        void RemoveFocusChangedEventHandler();
        void RemoveAllEventHandlers();
    }

    [ComImport, Guid("d22108aa-8ac5-49a5-837b-37bbb3d7591e"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    public interface IUIAutomationElement
    {
        void SetFocus();
        [return: MarshalAs(UnmanagedType.SafeArray, SafeArraySubType = VarEnum.VT_I4)]
        int[] GetRuntimeId();
        void FindFirst();
        void FindAll();
        void FindFirstBuildCache();
        void FindAllBuildCache();
        void BuildUpdatedCache();
        [return: MarshalAs(UnmanagedType.Struct)]
        object GetCurrentPropertyValue(int property);
        void GetCurrentPropertyValueEx();
        void GetCachedPropertyValue();
        void GetCachedPropertyValueEx();
        void GetCurrentPatternAs();
        void GetCachedPatternAs();
        [return: MarshalAs(UnmanagedType.IUnknown)]
        object GetCurrentPattern(int pattern);
    }

    [ComImport, Guid("4042c624-389c-4afc-a630-9df854a541fc"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    public interface IUIAutomationTreeWalker
    {
        IUIAutomationElement GetParentElement(IUIAutomationElement element);
        IUIAutomationElement GetFirstChildElement(IUIAutomationElement element);
        IUIAutomationElement GetLastChildElement(IUIAutomationElement element);
        IUIAutomationElement GetNextSiblingElement(IUIAutomationElement element);
        IUIAutomationElement GetPreviousSiblingElement(IUIAutomationElement element);
    }

    [ComImport, Guid("fb377fbe-8ea6-46d5-9c73-6499642d3059"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    public interface IUIAutomationInvokePattern
    {
        void Invoke();
    }

    [ComImport, Guid("94cf8058-9b8d-4ab9-8bfd-4cd0a33c8c70"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    public interface IUIAutomationTogglePattern
    {
        void Toggle();
    }

    [ComImport, Guid("a94cd8b1-0844-4cd6-9d2d-640537ab39e9"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    public interface IUIAutomationValuePattern
    {
        void SetValue([MarshalAs(UnmanagedType.BStr)] string value);
    }

    [ComImport, Guid("59213f4f-7346-49e5-b120-80555987a148"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    public interface IUIAutomationRangeValuePattern
    {
        void SetValue(double value);
    }

    [ComImport, Guid("a8efa66a-0fda-421a-9194-38021f3578ea"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    public interface IUIAutomationSelectionItemPattern
    {
        void Select();
    }

    [ComImport, Guid("b488300f-d015-4f19-9c29-bb595e3645ef"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    public interface IUIAutomationScrollItemPattern
    {
        void ScrollIntoView();
    }

    [ComImport, Guid("146c3c17-f12e-4e22-8c27-f894b9b79c69"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    public interface IUIAutomationEventHandler
    {
        void HandleAutomationEvent(IUIAutomationElement sender, int eventId);
    }

    [ComImport, Guid("40cd37d4-c756-4b0c-8c6f-bddfeeb13b50"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    public interface IUIAutomationPropertyChangedEventHandler
    {
        void HandlePropertyChangedEvent(IUIAutomationElement sender, int property, [MarshalAs(UnmanagedType.Struct)] object value);
    }

    [ComImport, Guid("e81d1b4e-11c5-42f8-9754-e7036c79f054"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    public interface IUIAutomationStructureChangedEventHandler
    {
        void HandleStructureChangedEvent(IUIAutomationElement sender, int change, [MarshalAs(UnmanagedType.SafeArray, SafeArraySubType = VarEnum.VT_I4)] int[] runtimeId);
    }

    [ComImport, Guid("c270f6b5-5c69-4290-9745-7a7f97169468"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    public interface IUIAutomationFocusChangedEventHandler
    {
        void HandleFocusChangedEvent(IUIAutomationElement sender);
    }

    public static class Ids
    {
        public const int Focused = 20005;
        public const int Structure = 20002;
        public const int MenuOpened = 20003;

        public const int Bounds = 30001;
        public const int ProcessId = 30002;
        public const int ControlType = 30003;
        public const int LocalizedControlType = 30004;
        public const int Name = 30005;
        public const int HasKeyboardFocus = 30008;
        public const int ClickablePoint = 30014;
        public const int IsKeyboardFocusable = 30009;
        public const int IsEnabled = 30010;
        public const int AutomationId = 30011;
        public const int ClassName = 30012;
        public const int HelpText = 30013;
        public const int IsOffscreen = 30022;
        public const int Orientation = 30023;
        public const int IsInvokeAvailable = 30031;
        public const int IsRangeValueAvailable = 30033;
        public const int IsScrollItemAvailable = 30035;
        public const int IsSelectionItemAvailable = 30036;
        public const int IsToggleAvailable = 30041;
        public const int IsValueAvailable = 30043;
        public const int Value = 30045;
        public const int ValueIsReadOnly = 30046;
        public const int RangeValue = 30047;
        public const int RangeIsReadOnly = 30048;
        public const int RangeMinimum = 30049;
        public const int RangeMaximum = 30050;
        public const int RangeLargeChange = 30051;
        public const int RangeSmallChange = 30052;
        public const int IsSelected = 30079;
        public const int ToggleState = 30086;
        public const int PositionInSet = 30152;
        public const int SizeOfSet = 30153;
        public const int HeadingLevel = 30173;

        public const int Invoke = 10000;
        public const int ValuePattern = 10002;
        public const int RangeValuePattern = 10003;
        public const int SelectionItem = 10010;
        public const int Toggle = 10015;
        public const int ScrollItem = 10017;

        public const int Button = 50000;
        public const int CheckBox = 50002;
        public const int ComboBox = 50003;
        public const int Edit = 50004;
        public const int Hyperlink = 50005;
        public const int Image = 50006;
        public const int ListItem = 50007;
        public const int List = 50008;
        public const int ProgressBar = 50012;
        public const int RadioButton = 50013;
        public const int Slider = 50015;
        public const int TabItem = 50019;
        public const int Text = 50020;
        public const int Group = 50026;

        public const int HeadingNone = 80050;
        public const int Heading2 = 80052;

        public const int Subtree = 7;
    }

    public static class Client
    {
        public static nint Pointer<T>(object handler) => Marshal.GetComInterfaceForObject(handler, typeof(T));

        public static IUIAutomation Make() => (IUIAutomation)Activator.CreateInstance(Type.GetTypeFromCLSID(new Guid("e22ad333-b25f-460c-83d0-0581107395c9")));

        public static unsafe void ShowContextMenu(IUIAutomationElement element)
        {
            var unknown = Marshal.GetIUnknownForObject(element);
            try
            {
                var id = new Guid("8471DF34-AEE0-4A01-A7DE-7DB9AF12C296");
                Marshal.ThrowExceptionForHR(Marshal.QueryInterface(unknown, in id, out var third));
                try
                {
                    var table = *(nint**)third;
                    var show = (delegate* unmanaged[Stdcall]<nint, int>)table[3 + 82 + 6];
                    Marshal.ThrowExceptionForHR(show(third));
                }
                finally
                {
                    Marshal.Release(third);
                }
            }
            finally
            {
                Marshal.Release(unknown);
            }
        }
    }

    public static class Printed
    {
        public static string Tree(IUIAutomationTreeWalker walker, IUIAutomationElement element, bool bounds)
        {
            var output = new StringBuilder();
            Print(walker, element, 0, bounds, output);
            return output.ToString();
        }

        private static void Print(IUIAutomationTreeWalker walker, IUIAutomationElement element, int depth, bool bounds, StringBuilder output)
        {
            output.Append(' ', depth * 2).AppendLine(Describe(element, bounds));
            for (var kid = walker.GetFirstChildElement(element); kid != null; kid = walker.GetNextSiblingElement(kid))
            {
                Print(walker, kid, depth + 1, bounds, output);
            }
        }

        public static string Describe(IUIAutomationElement element, bool bounds)
        {
            object Get(int property)
            {
                try
                {
                    return element.GetCurrentPropertyValue(property);
                }
                catch (COMException e)
                {
                    return $"error 0x{e.HResult:x8}";
                }
            }

            var said = new List<string> { Get(Ids.LocalizedControlType) as string ?? "?" };
            if (Get(Ids.Name) is string { Length: > 0 } name)
            {
                said.Add($"\"{name}\"");
            }

            if (Get(Ids.IsValueAvailable) is true && Get(Ids.Value) is string { Length: > 0 } value)
            {
                said.Add($"value \"{value}\"{(Get(Ids.ValueIsReadOnly) is true ? " read only" : "")}");
            }

            if (Get(Ids.IsRangeValueAvailable) is true)
            {
                said.Add($"{Get(Ids.RangeValue)} of {Get(Ids.RangeMinimum)} to {Get(Ids.RangeMaximum)}{(Get(Ids.RangeIsReadOnly) is true ? " read only" : "")}");
            }

            if (Get(Ids.IsToggleAvailable) is true)
            {
                said.Add(Get(Ids.ToggleState) switch { 0 => "off", 1 => "on", _ => "mixed" });
            }

            if (Get(Ids.IsSelectionItemAvailable) is true)
            {
                said.Add(Get(Ids.IsSelected) is true ? "selected" : "not selected");
            }

            if (Get(Ids.IsInvokeAvailable) is true)
            {
                said.Add("invokes");
            }

            if (Get(Ids.HeadingLevel) is int level and > Ids.HeadingNone and <= Ids.HeadingNone + 9)
            {
                said.Add($"heading {level - Ids.HeadingNone}");
            }

            if (Get(Ids.PositionInSet) is int place and > 0)
            {
                said.Add($"{place} of {Get(Ids.SizeOfSet)}");
            }

            if (Get(Ids.HelpText) is string { Length: > 0 } help)
            {
                said.Add($"help \"{help}\"");
            }

            if (Get(Ids.IsEnabled) is false)
            {
                said.Add("disabled");
            }

            if (Get(Ids.IsKeyboardFocusable) is true)
            {
                said.Add(Get(Ids.HasKeyboardFocus) is true ? "focused" : "focusable");
            }

            if (Get(Ids.IsOffscreen) is true)
            {
                said.Add("off screen");
            }

            if (bounds && Get(Ids.Bounds) is double[] { Length: 4 } box)
            {
                said.Add($"[{box[0]:0}, {box[1]:0}, {box[2]:0}, {box[3]:0}]");
            }

            if (Get(Ids.ClassName) is string { Length: > 0 } type)
            {
                said.Add($"({type})");
            }

            return string.Join(", ", said);
        }
    }
}
