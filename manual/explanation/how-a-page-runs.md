# How a page runs

What the engine does with a page, and what it leaves to the app. The calls are in the guides [for C](../how-to/embed-from-c.md) and [for C#](../how-to/embed-from-csharp.md). [Why Loom is built this way](design.md) has the reasons.

## Two halves

**The engine** has the page: its states, its actions, its views. It works out how large everything is and where it goes, and how it moves there. It draws nothing, has no window, and reads no mouse.

**The app** has the rest. It draws what the engine gives, passes on input and time, and answers questions: how wide a text is, what a word is in the user's language, what one of its functions gives.

In a XAML app on Windows, Loom's presenter is most of the second half. Another app writes it once, for all its pages.

## The engine never acts by itself

It has no thread that runs on and no timer. It works only while the app calls it.

- **What a page wants done waits.** `emit`, an action of the app, a list that should scroll: each becomes an event in a queue, and the app takes it out when the engine is done. So the app can do anything then, also close the page.
- **What is due later, it says.** Each update names the time of the next one, for a timer or a view that has faded out.
- **When something has changed, it says so.** It asks for an update once, and the app does it on its next frame.

Between that, a page costs no time at all.

## One update

1. The app passes on what happened: a press, a key, new data, an answer. Each comes with its time, and the page first runs up to that time. So a timer that was due before the press runs before it.
2. On the next frame of the window, the app asks for an update.
3. The engine runs what is due, works out again what reads something that has changed, and lays out what that moves.
4. The app gets the finished items, and what is new in them. It draws.
5. The app takes the events.

**An action doesn't see what its own calls did.** They wait until it is over. So after `music.play(true)`, a `music.isPlaying()` in the same action still gives the value from before.

**There are two times.** One only goes forward, and everything that moves or waits goes by it. The other is the time of day, which the page reads with [`time.now`](../reference/language/time.md#timenow). The user can set that one back, and no timer minds.

## The compiled page

The app has no `.loom` files. [`loom-compile`](../reference/loom-compile.md) turns each into a compiled page while the app builds.

- A page with a mistake stops the build, and reaches no user.
- To open a page, nothing is read as text or checked for mistakes.
- The app has no compiler in it, but for a build in which pages follow their files as you edit them.

Any number of places can show one page. Each has states of its own.

**When it opens, the page is compared with the app.** If it asks for a function that the app doesn't have, it doesn't open, and the error names the function. If it needs parameters that the app hasn't given yet, it waits for them.

## Items

The engine gives a page as one flat list of items: a text, a picture, a control, a group. Each has a place, a look and a number that stays the same as long as the item exists.

**Everything is decided already**: which color a hovered button has, which rows there are, what lies on top. Every edge is on a whole pixel while nothing moves. The app draws it and changes nothing.

Beside the list, the engine says what is new since the last update. A renderer that keeps an object for each item, as the one on Windows does, then touches only those. When one text changes, it draws one text.

## Animations

**An item always has its final value.** When a view fades to half, its opacity is one half from the first moment. The animation beside it says where it comes from, how long it takes, and on which curve.

The app plays it. On Windows the compositor does, and the engine isn't called until something else happens.

- An app that plays nothing still shows the right page.
- A press finds a view where it is on the screen at that moment: the engine works out how far it has come.
- An animation that is interrupted goes on from where it was, as a new one.
- **A view that goes** stays in the list until its transition is over. It takes no more input.

## Lists

**The app scrolls**, with what its system has for that. So a list follows the finger, and a throw goes on, while the app is busy. It tells the engine where the list is and where it will come to rest.

**Only rows near the screen exist.** The engine builds them from one and a half screens before the place to two and a half behind it. It lets go of those that are more than two screens before or three behind. All other rows have only a key and a height, and a height that was never measured is guessed from the others.

**What is on the screen stays there.** When rows come above it, the start of the list moves up, below zero if it must, and not the rows that somebody reads.

### Rows that the app keeps

A list with thousands of rows, such as all chats, needn't go into the page. The app gives it a number and a length, and the engine asks for the rows it needs. In the page it looks like any other list. It can be looped over and counted, and the app sorts and filters it.

It can have up to 2^60 rows, and 2^28 in a 32-bit app.

## Questions

| The engine asks | When |
| --- | --- |
| How large is this text, and what is at this point of it? | While it lays out, or for a press. The same text may be asked for often. |
| How large is this picture, control or view of the app? | When the page gives it no size |
| What does this function give? | Whenever the page needs the value |
| What does this source give, now and from now on? | When the page opens, and when an argument changes |
| What are rows 200 to 240, and where is the row with this key? | When rows come near the screen, or the page scrolls to one |
| What is this text in the user's language? How is this number or date written? | Once for each, until the language or the time zone changes |

All are asked on the thread of the page, inside a call of the app, and answered at once.

**What takes time is no question.** With `await`, the page sends an event and goes on, and only the action that waits stands still. The app answers when it can. If the page no longer waits, the app hears of that and can stop.

## Threads

A page runs on one thread, the one that made its context. In a XAML app that is the UI thread. A compiled page can be used on several at once, and a finished frame can be drawn on another thread.

## When something goes wrong

**Each fault stops as little as it can.**

| What | Then |
| --- | --- |
| A page has a mistake that the compiler finds | The app doesn't build |
| It asks for something that the app doesn't have | It doesn't open |
| [An index is outside its list](../reference/language/files.md#mistakes-while-a-page-runs), or a function calls itself too often | The action, the row or the page around it stops. The app is told the file and the line. |
| An action runs too long | It ends after 100,000 steps |
| An `await` fails, and nothing in the page catches it | The action ends, and the app is told |
| The app's own code fails, and says so | What asked for it stops, as with a mistake in the page |
| The app's own code throws into the engine | The app ends. In C#, the runtime catches it before. |
| The engine itself has a fault | That page is empty for good. The other pages and the app go on. |

This is so in a port, which is how the presenter and new apps show pages. In [a view](../../docs/INTERFACE.md#views) a page goes on after more of them.
