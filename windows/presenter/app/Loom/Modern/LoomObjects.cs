#nullable enable

#if CSWINRT3_0
using WindowsRuntime.InteropServices;
#else
using WinRT;
#endif

namespace Loom
{
    internal static unsafe partial class LoomNative
    {
#if CSWINRT3_0
        public static object? ToManaged(nint value) => WindowsRuntimeMarshal.ConvertToManaged((void*)value);

        public static nint ToNative(object? value) => value == null ? 0 : (nint)WindowsRuntimeMarshal.ConvertToUnmanaged(value);
#else
        public static object? ToManaged(nint value) => MarshalInspectable<object>.FromAbi(value);

        public static nint ToNative(object? value) => value == null ? 0 : MarshalInspectable<object>.FromManaged(value);
#endif
    }
}
