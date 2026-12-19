<!-- verified=68e82b7 sources=compiler/src/codegen/scene3d.rs compiler/src/codegen/views.rs page/src/layout.rs page/src/drawing.rs engine/src/drawn.rs include/loom.h -->
# 3D scenes

`Scene3D` and the nodes inside it: models, meshes, lights and groups, and the modifiers that place and move them. Read it before you put a 3D model on a page, and read [what the engine does with a scene](#what-the-engine-does-with-a-scene) first.

```loom
state spinning = true

VStack(spacing: 12) {
    Scene3D(camera: .perspective(fov: 30, position: [0, 0, 5], target: [0, 0, 0])) {
        Light(.ambient, intensity: 0.5)
        Light(.directional, intensity: 1, direction: [-0.3, -1, -0.6])
        Model("star", material: "gold")
            .rotation([0, 0, 10])
            .spin(spinning ? [0, 90, 0] : [0, 0, 0])
            .id("star")
    }
    .frame(width: 160, height: 160)
    Button(spinning ? "Stop" : "Spin") { spinning = !spinning }
}
```

## Scene3D

`Scene3D(camera: ...) { ... }` is a 3D scene. Its children are 3D nodes, `for`, `if` and components; any other view inside it doesn't compile. In the scene, y grows up and the camera looks along -z.

| Camera | Meaning |
| --- | --- |
| `.perspective(fov:, position:, target:)` | A camera at `position`, looking at `target`, whose view spans `fov` degrees from top to bottom. |
| `.ortho(size:, position:, target:)` | A camera without perspective, whose view is `size` high. |
| `.follow(id, offset:, smoothing:)` | A camera that follows the node with that `.id`, from `offset`. |

Positions, directions and sizes are lists of three numbers, `[x, y, z]`. A camera other than these doesn't compile.

The scene also takes `background:`, `fog:`, `fogColor:`, `shadows:`, `paused:` and `exposure:`.

## Nodes

| Node | Arguments |
| --- | --- |
| `Model(asset)` | A model the app knows by that name. Optional `color:` and `material:`. It can hold other nodes. |
| `Mesh(shape)` | A `.box` (the default), `.sphere`, `.plane` or `.cylinder`. Optional `size:`, `color:` and `material:`. |
| `Light(kind)` | `.directional` (the default), `.ambient` or `.point`. Optional `color:`, `intensity:`, `direction:`, `shadow:` and `range:`. |
| `Group { ... }` | Holds nodes, which move with it. It takes no arguments. |

A `material:` is a name, such as `"gold"`, that the app turns into a look of its own.

## Modifiers

The compiler checks these and keeps them with the node. Until the engine passes the scene to the app, as the next section says, they change nothing on screen.

| Modifier | Meaning |
| --- | --- |
| `position([x, y, z])` | Where the node is, in its parent. |
| `rotation([x, y, z])` | Its rotation about each axis, in degrees. |
| `scale(s)`, `scale([x, y, z])` | Its scale. |
| `size(s)`, `size([x, y, z])` | The size of a mesh. |
| `color(c)`, `material(m)` | Its color, or its look by name. |
| `visible(false)` | Hides it. |
| `castShadow(false)`, `receiveShadow(false)` | Whether it casts shadows, and whether shadows fall on it. `shadow` is another name for `castShadow`. |
| `spin([x, y, z])` | A steady turn about each axis, in degrees a second. |
| `move([x, y, z], wrap: [low, high])` | A steady movement, in units a second, kept between `low` and `high`. |
| `play(clip, loop:, blend:, speed:, time:)` | Plays one of a model's own animations by name. Only the clip is required. |
| `stop()`, `stop(condition)` | Stops it. |
| `time(t)` | Shows it at `t` seconds. |
| `id(name)` | Names the node, for a `.follow` camera. |

## What the engine does with a scene

The engine checks the scene and lays it out as one box. It takes all the space it is offered, and 320 points along a direction with no limit, so give it a `frame`. Each node is an item inside that box, named by its `.id`.

The app gets the box as one of its own content items, named `scene3D`. The engine doesn't pass the camera, the lights and the models to the app yet, so the app has nothing to draw in it.

## Not yet

These compile to an error that says they aren't supported yet: `Panel3D`, the modifiers `attach`, `mix`, `hoverable`, `tag`, `events`, `meshes`, `materialColors`, `part` and `speed`, and the `g3d` functions `pick`, `position`, `play`, `stop`, `setSpeed`, `setTime`, `clips` and `setCamera`.

Nor are `Voxels`, `Terrain`, `GlyphGrass`, `Particles3D` and `NavGrid`; physics (`body3d`, `joint3d` and `Scene3D(fields:)`); glyph looks (`ascii`, `.glyphs` and `.water` materials, `sway`); and the character modifiers `footIK`, `lookAt`, `springBones` and `locomotion`.
