<img src="icon.svg" width="96" align="right" alt="">

# MWAT

**Mobile Web App Tester.** Another AI slop project that solves a nonexistent problem.

[Léelo en español](README.es.md) · [Action reference](docs/manual.md) · [Demo video](https://github.com/Minnemann-dev/mwat/releases/download/v0.5.1/MWAT-demo.mp4)

Chrome has done this for years: press F12, click the tiny phone icon, pick a device. It is free, it is already installed, and it was built by people who get paid for it.

MWAT is 12,000 lines of code that save you those two clicks. The phone floats on your desktop and has a nice frame. It is written in Rust, so at least the slop is mostly memory-safe.

![A phone running a website, floating over the desktop, with glass cards around it for device, network, colors and performance](docs/cards.jpg)

## On video

[![Three devices showing the same mug shop: what is tapped on one is repeated on the others](docs/video.jpg)](https://github.com/Minnemann-dev/mwat/releases/download/v0.5.1/MWAT-demo.mp4)

Four and a half minutes, with music and in Spanish: what it does, three accounts at once, and a responsive test on three screens. The shop is made up. So is the enthusiasm.

## What it does

- **A phone and nothing else.** No window, no toolbar. Just the phone on your desktop with your site inside, and a small tag above it with its name, minimize and close. Clicks outside it reach whatever is behind.
- **Options only when you ask.** The side button opens glass cards around the phone: device, network, size, colors and how much transparency you can take. Press it again and they go away, which is their best feature.
- **Clones.** Open the same site on several phones, each with its own session, name and color. Be the admin, the customer and the user who breaks everything, all at once.
- **Performance at a glance.** How long until the page shows up, what the HTML, CSS, JavaScript, images and APIs took, and which API to blame.
- **An inspector.** API calls with headers, payload, response and cURL, plus the console, cookies and storage. The full Chromium DevTools are one button away, because that problem was already solved too.
- **Screenshots with the frame**, to convince a client that the site is finished.
- **Demo videos.** Press record, use the phone, press stop. You get an MP4 with the frame, the touches, smooth zooms and no awkward pauses, and a GIF if you want one.
- **Permissions and GPS.** Allow, block or forget location, camera and the rest, site by site. Put the phone in Tokyo, or take away its signal and see how your app copes.
- **A herd.** With several phones open, line them up, make them fit, minimize them all or keep them together, so that moving or resizing one does it to all.
- **Shared touches.** What you tap, drag or type on one phone is repeated on the others, on the same element even if the models differ. One mistake, on every screen at once.
- **An AI can drive.** See below. It was going to happen anyway.

It comes with iPhone, Galaxy, Pixel, Redmi and iPad mini, or any size you type.

![The inspector next to the phone, showing a list of API calls and a JSON response](docs/inspector.jpg)

## Let Claude do it

MWAT is also an [MCP](https://modelcontextprotocol.io) server, so an AI can use the phone: open pages, tap, type, scroll, pinch, take screenshots, read the console and the API calls, change device, network or permissions, clone phones, and film the result. Now the slop tests itself.

> Test the sign-up on localhost:3000 with location blocked, and record a 20 second demo of the happy path.

![Demo recorded by MWAT: a phone orders a coffee while captions explain each step](docs/demo.gif)

A script ordered that coffee through the same tools Claude gets. Nobody edited it.

**Claude Code.** Install MWAT, open the cards, press *Claude* and then *Conectar*. That's it. Or use the plugin, which adds the `/mwat:test` and `/mwat:demo` skills:

```
claude plugin marketplace add Minnemann-dev/mwat
claude plugin install mwat@mwat
```

**Claude Code inside WSL.** It keeps its own configuration, so it gets its own button: while Linux is running it shows up as *Claude Code en Ubuntu*, or whatever yours is called. Linux paths work when saving.

**Claude Desktop.** Same place, *Crear extensión*. It makes a file called `MWAT.mcpb`: drag it onto the Claude window and press Install.

**Anything else that speaks MCP.** *Copiar configuración*, and paste it wherever your tool wants it. The command is `mwat.exe mcp`. Only Claude Code has really been tested; the Claude Desktop extension passes its validator, which is what every extension says before breaking.

**Taps can be trusted.** Before tapping, it waits for the loading screen to go away and for the button to stop moving, checks what ended up under the finger, and says so if nothing happened. Which is more than most people do.

**Videos can be fixed.** Long demos are filmed in chapters: if one goes wrong you film only that one again, and they are exported as a single video. The camera moves in on new messages and errors for as long as it takes to read them, can single out one phone among several, and debug bars can be hidden.

While the AI works, the capsule above the phone says what it is doing, and *Detener* stops it. The AI gets the same phone as you, with your sessions in it. If that worries you, good: give it a clone that starts from scratch.

## Should you use it?

| If you want to | Use |
|---|---|
| See how your site looks on a phone | Chrome DevTools. Really |
| Find out why it breaks in Safari | A real iPhone. This is Chromium in an iPhone costume |
| Be logged in with three accounts at once | Fine, MWAT |
| Have an AI click through your site while you get coffee | MWAT, sadly |
| Look at a phone on your screen while holding a phone | MWAT. No judgment |

## Install

You need Windows 11. Download the installer from [Releases](https://github.com/Minnemann-dev/mwat/releases/latest) and run it. It is not signed, because certificates cost money and this is free, so Windows may warn you about an unknown publisher: *More info*, then *Run anyway*. If you'd rather not trust a stranger's .exe, good instinct.

To compile it yourself, like our ancestors did, get [Rust](https://rustup.rs) with the MSVC toolchain, and [Node](https://nodejs.org), which only runs the build tool.

```powershell
git clone https://github.com/Minnemann-dev/mwat
cd mwat
npx @tauri-apps/cli build    # the installer ends up in src-tauri/target/release/bundle/nsis
```

To try it without installing, run `cargo run` inside `src-tauri`.

The interface is only in Spanish. Think of it as a free language course.

## How to use it

Type an address. For a local project the port is enough: `3000` opens `http://localhost:3000`.

| To | Mouse | Keyboard |
|---|---|---|
| Change the address | The phone's address bar, or the button on its left side | Ctrl+L |
| Show or hide the cards | The button on its right side, or right-click the frame | F9 |
| Move the phone | Drag the frame | |
| Rotate | *Girar* | F8 |
| Reload, or skip the cache | Reload button | F5, Ctrl+F5 |
| Go full screen, like an installed web app | *Pantalla completa* | F11 |
| Make it bigger or smaller, or fit the screen | *Tamaño* | Ctrl with +, − or 0 |
| Clone it | *Clonar* | Ctrl+D |
| Line up, fit or minimize every phone | *Teléfonos* card, with two or more open | |
| Move and resize them as one | *Mantener juntos* | |
| Tap and type on all of them at once | *Compartir toques y texto* | |
| Find out which version you have | At the bottom of the colors card | |
| Record a video | *Grabar*, and *Terminar* above the phone | |
| Open the inspector, or the full DevTools | *Inspector* | F12, Ctrl+Shift+I |
| Rename it | Click the name above the phone | |
| Minimize or close it | − and ✕ above the phone | Ctrl+W closes |

Every action, with its options, values and limits, is in the [action reference](docs/manual.md).

**Clones** can start with your current session or from scratch. The first option copies every cookie, plus the localStorage, sessionStorage and IndexedDB of the open site. Closing a clone keeps its session; deleting it removes the session from disk.

**Sharing touches and text** looks for the same element on each phone, not the same position. If it isn't there, that phone touches nothing and says so. Scrolling, the address, back, reload and the answers to the page's dialogs are shared too; permissions, files and cross-origin iframes are not. Passwords only travel between phones with the same site open, and nothing you type is stored. While it is on, a link shows next to the name: press it to stop. It also turns off when you close the app.

**Performance** uses LCP, the moment the main content appears, with [Google's thresholds](https://web.dev/articles/defining-core-web-vitals-thresholds): fast up to 2.5 seconds, slow from 4.

## Limits

This is the serious part.

- The engine is Chromium. It simulates the screen, touch and user agent, **not the bugs that only exist in Safari**.
- The height of the browser bars is an approximation. On a real phone it changes with the version and while scrolling.
- Videos have no sound.
- Reload on save does not work with folders inside WSL: Windows never hears about those changes. The one in your dev server does.
- Links that open a new tab or window load in the same phone. Logins that depend on a popup may fail.
- The API list does not include cross-origin iframes or service workers. The full DevTools do.
- Clones do not copy caches or service workers. If your server allows one session per account, a clone may log the original out.
- `sessionStorage` is lost when you close a phone, as in any browser.
- The glass needs Windows 11 with transparency effects on. Otherwise the cards are opaque. The dark theme darkens whatever is behind when it is very bright, and the light one does the opposite, so text stays readable at any transparency. Nobody has tried Windows 10.
- Screenshots, videos, cookies and *cURL* commands can contain private data. Look before you paste.

## Development

```powershell
cd src-tauri; cargo run          # open the app
cd src-tauri; cargo test         # tests
node test/plan.mjs               # layout of the phone and the cards
node test/look.mjs               # text contrast in every color (uses Edge)
node test/timeline.mjs           # how a recording gets edited
node test/video.mjs              # MP4 and GIF files (uses Edge)
node test-site/server.mjs        # test site on http://localhost:4599
```

To add a phone, add a line to `src-tauri/src/devices.rs`.

The site runs in a webview with no permissions over the app. New commands must be declared in `src-tauri/build.rs` and `src-tauri/capabilities/`, or nothing can call them.

The AI's tools are described in `src-tauri/src/agent/tools.json`, and its skills live in `claude/skills`.

Settings and sessions live in `%LOCALAPPDATA%\dev.mwat.app`. Set `MWAT_HOME` to use another folder and leave yours alone. `MWAT_SOLID` turns the glass off.

The code comments are in Spanish as well. The course includes homework.

## License

[MIT](LICENSE). The Inter typeface and the Lucide icons keep their own licenses, in `ui/licenses`.

iPhone, Galaxy, Pixel and the rest are trademarks of their owners, who have nothing to do with this and would probably like to keep it that way.
