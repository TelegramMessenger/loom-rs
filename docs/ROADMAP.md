# Roadmap

Where Loom stands and what comes next. Nothing here has a date, and the order can change.

## What works

- **The language**: states, views, components, modules, functions, handlers, timers and `async` actions, compiled to a checked binary page.
- **The engine**: running a page, layout with stacks, grids and lazy lists, scrolling, animation and transitions, keys and focus, and text measured by the app. It runs wherever Rust does.
- **Windows**: a renderer on the system compositor, a XAML element for WinUI 3 and UWP, controls and text fields from XAML, UI Automation for screen readers, and C# classes generated for each page.
- **Editors**: VS Code and Visual Studio.

## Next

- **The rest of Swift Loom**: everything that [the feature list](FEATURES.md) marks Not yet or Partly.
- **Screen readers** on other systems, from the description of the page that Windows uses.
- **A `loom` command** that checks a page, draws it to a picture and prints its items, for people and for coding agents.
- **Conformance tests**: one set of pages and answers that every renderer and every system must pass.
- **Limits** on the time and memory a page can take, and an engine that survives a fault inside it.
- **3D**: models, cameras, lights and motion.
- **More of what apps need**: long lists that the app draws itself, a rich text editor, and more controls.
- **Renderers for other systems.**

## Later

- **A compositor of our own**, so that a page is drawn on its own thread and the system only shows it.
- **Taking on more of an app** than a page inside it.

Questions and ideas are welcome in the issues.
