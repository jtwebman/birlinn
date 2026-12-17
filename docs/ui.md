# Rune UI and the Rust core

Use **Rune UI** to build a complete Birlinn app. The generated project shares Rust views, input handling and services across targets. You own the visual design. A phone can open a separate editor while the desktop shows the list and editor together.

If you already have a UI, you can use the **`birlinn` core crate** independently. It has no Rune dependency. The CLI templates, Lab and `birlinn-native` package do depend on Rune. The alpha does not generate platform controls or language bindings from a Rune view.

## Which code do you maintain?

| Decision | Shared Rune UI | Your own UI with the Rust core |
| --- | --- | --- |
| Screens | Maintain a Rust view and adapt it to the available space and input devices. | Maintain each UI and its connection to the application state. |
| Visual design | Share layout, colors and components. Fonts, scaling and platform settings can still vary. | Use the toolkit’s controls and tune each screen for visual consistency. |
| Platform integration | Use the generated hosts, Rune input handling and optional providers. | Supply the host, bindings, event delivery and any platform adapters you need. |
| Size and speed | Measure startup, memory and package size with the [renderer guide](rendering.md). | Omitting Rune can save space. Measure the cost of your toolkit, runtime and bindings too. |
| Testing | Share view tests, then check each platform’s keyboard, accessibility and layout. | Share the Rust tests and run UI and accessibility tests for each implementation. |

For example, a reading list can share search, paging, read counts and error handling. Keep the text editor, focus and scroll position in the view. Report the visible range to [`Pager`](../src/paging.rs) and send actions with stable book IDs. A delayed reply from an old search must never replace the current results. The [paging tests](../tests/paging.rs) exercise that rule without opening a window.

The [reading-list template](../cli/reading-list/) illustrates the split. Its `domain` module contains ordinary Rust. Its `app` and `ui` modules also use Rune types. To reuse the model in a different host, start with the domain and service contracts. A host written in another language needs a binding layer owned by the application.

## Custom drawing and accessibility

A button has two jobs. It has to look right, and it has to tell the operating system what it does. Rune draws the pixels and can publish a separate accessibility tree. An ordinary row can expose a name, role, checked state and action without creating a platform button for each book.

- Give interactive elements a meaningful label, role and current state. Route pointer, keyboard and accessibility activation to the same action.
- Make focus visible and support keyboard navigation. Use a text input for editable text. Drawing a label in an outlined rectangle does not give it editing behavior.
- Expose meaningful elements inside a custom drawing. For a virtual list, verify that focus, scrolling and selection still work as rows enter and leave the viewport.

The [reading-list view](../cli/reading-list/src/ui/mod.rs) uses a focusable row with `.role("button")`, `.label(...)`, `.checked(...)` and `.on_press(...)`. Our [platform checks](../benchmarks/build.md#check-accessibility-actions) toggle a book and select a filter through Windows UI Automation and Android accessibility actions. On Android the tested toggles expose `ACTION_CLICK` even though the XML dump reports `clickable="false"`. Tools that select only by that flag can miss them.

Use the [UI runner](../testing/) on Android, Windows or Linux to turn these labels and states into replayable user journeys. Its reading-list example checks the selected filter, query, visible rows and empty state after each action. A failing property produces a trace and the runner tries to find a shorter sequence that reproduces it.

Finish with a screen reader on each target. Check the spoken title and state, focus order, announcements after changes and navigation beyond the first screenful. Automated action checks alone cannot tell you how understandable the experience sounds.
