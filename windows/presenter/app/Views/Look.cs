using System;

namespace Loom.Views
{
    internal static class Look
    {
        public static readonly LoomTextStyle[] Fonts =
        [
            new("body", "Segoe UI Variable Text", 14),
            new("subtitle", "Segoe UI Variable Text", 14, 600),
            new("caption", "Segoe UI Variable Small", 12),
            new("icon", "Segoe Fluent Icons", 25),
            new("iconSmall", "Segoe Fluent Icons", 16),
            new("fileIcon", "Loom Icons", 24),
            new("mixed", "Loom Icons, Segoe UI", 16),
            new("typed", "Segoe UI, Loom Icons", 16)
        ];

        public static LoomThemeColor[] Colors(bool dark) =>
        [
            ("text", dark ? 0xffffffff : 0xff111111),
            ("secondary", dark ? 0xff9d9d9d : 0xff666666),
            ("disabled", dark ? 0x5dffffffu : 0x5c000000u),
            ("danger", dark ? 0xffff99a4 : 0xffc42b1c),
            ("card", dark ? 0x0dffffff : 0xb3ffffff),
            ("cardOver", dark ? 0x15ffffffu : 0x80f9f9f9),
            ("cardPressed", dark ? 0x08ffffffu : 0x4df9f9f9),
            ("cardLine", dark ? 0x19000000u : 0x0f000000u),
            new("cardLineOver", dark ? 0x12ffffffu : 0x0f000000u, new(dark ? LoomEdge.Top : LoomEdge.Bottom, 3, false,
                (0.33, dark ? 0x18ffffffu : 0x29000000u), (1, dark ? 0x12ffffffu : 0x0f000000u))),
            ("cardLinePressed", dark ? 0x12ffffffu : 0x0f000000u),
            new("header", dark ? 0xff2c2c2c : 0xfff9f9f9, material: dark ? new(0xff2c2c2c, 0.15, 1) : new(0xfffcfcfc, 0, 1)),
            ("accent", 0xff2080f0)
        ];
    }
}
