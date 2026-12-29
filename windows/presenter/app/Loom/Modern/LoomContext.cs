#nullable enable

using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;

namespace Loom
{
    internal sealed unsafe partial class LoomContext
    {
        private static void* EndedCallback => (delegate* unmanaged[Cdecl]<void*, void>)&Ended;

        private static void* GraphicsCallback => (delegate* unmanaged[Cdecl]<void*, void*, nint>)&Graphics;

        private static void* RunCallback => (delegate* unmanaged[Cdecl]<void*, void>)&Run;

        [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
        private static void Ended(void* context) => Of(context).End();

        [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
        private static nint Graphics(void* context, void* compositor) => LoomView.GraphicsNow();

        [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
        private static void Run(void* state) => Run((nint)state);
    }
}
