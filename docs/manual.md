# MWAT action reference

Technical reference for everything MWAT 0.5.1 does: how to run each action, what it changes and where it stops. For an introduction with fewer tables and more sarcasm, see the [README](../README.md).

[Léelo en español](manual.es.md)

The interface is in Spanish, so labels appear here as they do on screen, in *italics*.

**Contents**

1. [Concepts](#1-concepts)
2. [Keyboard shortcuts](#2-keyboard-shortcuts)
3. [Navigation](#3-navigation)
4. [Device and screen](#4-device-and-screen)
5. [Network, reload and window](#5-network-reload-and-window)
6. [Appearance](#6-appearance)
7. [Permissions, GPS and page dialogs](#7-permissions-gps-and-page-dialogs)
8. [Several phones](#8-several-phones)
9. [Sharing touches and text](#9-sharing-touches-and-text)
10. [Performance](#10-performance)
11. [Inspector](#11-inspector)
12. [Screenshots and videos](#12-screenshots-and-videos)
13. [AI control (MCP)](#13-ai-control-mcp)
14. [Files and variables](#14-files-and-variables)

## 1. Concepts

| Element | What it is |
|---|---|
| **Phone** | A borderless window with a frame and a site inside. The first one is called *Principal* and cannot be deleted |
| **Clone** | Another phone, with its own session, name, color and settings |
| **Tag** | The capsule above the phone: name, shared touches link, minimize and close. It is always visible |
| **Cards** | The options around the phone. Open and close them with the button on the right edge, F9 or a right-click on the frame. Esc closes them |
| **Left button on the frame** | Opens the screen to change the address |

Move the phone by dragging its frame or its tag. Clicks outside it reach whatever is behind.

Only one copy of MWAT runs at a time: opening it again shows the main phone. Closing the last phone quits the program.

## 2. Keyboard shortcuts

They work whether the site or the interface has the focus.

| Shortcut | Action |
|---|---|
| Ctrl+L | Change the address |
| F5, Ctrl+R | Reload |
| Ctrl+F5, Shift+F5, Ctrl+Shift+R | Reload without cache |
| F8 | Rotate |
| F9 | Show or hide the cards |
| F11 | Full screen |
| F12 | Open the inspector |
| Ctrl+Shift+I | Open the Chromium DevTools |
| Ctrl and +, Ctrl and − | Make the phone 10% bigger or smaller |
| Ctrl+0 | Fit the phone to the screen |
| Ctrl+D | Clone |
| Ctrl+W | Close the phone |
| Esc | Close whatever is open inside the phone or, if nothing is, the cards |

## 3. Navigation

### Open an address

Ctrl+L, the simulated browser bar, the left button on the frame, or the field under the phone when the cards are open.

| You type | It opens |
|---|---|
| `3000` or `:3000` | `http://localhost:3000` |
| `5173/login` | `http://localhost:5173/login` |
| `localhost`, `*.localhost`, `*.local` or an IP, with or without a port | With `http://` |
| `example.com/path` | With `https://` |
| `http://…` or `https://…` | As typed |

Other schemes, such as `ftp:` or `file:`, are rejected. The address screen remembers the last 12 and shows up to 8, filtered as you type. Move through them with ↑ and ↓.

Invalid certificates are only accepted on this computer and the local network (`localhost`, `*.local`, `*.test` and private IPs).

### Back, forward and reload

| Action | Where |
|---|---|
| Back and forward | Arrows in the simulated browser, on models that have them, or in the bar under the phone |
| Reload | Button in the bar, F5 |
| Reload without cache | Ctrl+F5, or *Medir sin caché* on the *Rendimiento* card |

Links that would open another tab or window load in the same phone.

## 4. Device and screen

### Change the model

*Dispositivo* card. It changes the size, density, user agent, touch and frame, and reloads the page.

| Model | Identifier | Screen | Page, portrait | Page, landscape | Density |
|---|---|---|---|---|---|
| iPhone 16 Pro Max | `iphone-16-pro-max` | 440 × 956 | 440 × 760 | 832 × 369 | 3 |
| iPhone 16 Pro | `iphone-16-pro` | 402 × 874 | 402 × 678 | 750 × 331 | 3 |
| iPhone 15 | `iphone-15` | 393 × 852 | 393 × 659 | 734 × 322 | 3 |
| iPhone SE | `iphone-se` | 375 × 667 | 375 × 553 | 667 × 325 | 2 |
| Galaxy S24 Ultra | `galaxy-s24-ultra` | 384 × 832 | 384 × 716 | 760 × 276 | 3.75 |
| Galaxy S24 | `galaxy-s24` | 360 × 780 | 360 × 664 | 708 × 252 | 3 |
| Galaxy A54 | `galaxy-a54` | 412 × 892 | 412 × 776 | 820 × 304 | 2.625 |
| Pixel 9 Pro | `pixel-9-pro` | 427 × 952 | 427 × 832 | 872 × 319 | 3 |
| Pixel 8 | `pixel-8` | 412 × 915 | 412 × 795 | 835 × 304 | 2.625 |
| Redmi Note 13 | `redmi-note-13` | 393 × 873 | 393 × 757 | 801 × 285 | 2.75 |
| iPad mini | `ipad-mini` | 744 × 1133 | 744 × 1039 | 1133 × 650 | 2 |
| *A medida* (custom) | `custom` | 200 to 2000 wide, 200 to 3000 high | Same as the screen | Same as the screen | 1 to 4 |

Sizes are in CSS pixels. *Page* is what is left with the browser bars showing. Its height is an approximation.

### View, orientation and size

| Action | Where | Effect |
|---|---|---|
| Rotate | *Girar*, F8 | Switches between portrait and landscape without reloading |
| *Navegador* view | Conditions card | Shows the Safari or Chrome bars |
| *Pantalla completa* view | Same card, F11 | Removes the bars, like an installed web app, and enables the `env(safe-area-inset-*)` margins |
| Size | − and +, Ctrl with − or + | 40 to 150%, in steps of 10 |
| Fit | *Ajustar*, Ctrl+0 | The largest size that fits on the screen |

Size only changes how the phone looks on your desktop: the page keeps its dimensions.

## 5. Network, reload and window

### Simulate the network

| Option | Latency | Download | Upload |
|---|---|---|---|
| *Normal* | No limit | No limit | No limit |
| *4G* | 165 ms | 8.1 Mbit/s | 1.35 Mbit/s |
| *3G* | 2000 ms | 400 kbit/s | 400 kbit/s |
| *Sin red* | Offline | – | – |

It applies to one phone and goes back to *Normal* when you close it.

### Reload on save

*Elegir carpeta* watches a folder and its subfolders, and reloads the page 250 ms after the last change. It does not look inside `node_modules`, `.git`, `target`, `dist`, `.next` or `.cache`, unless you pick one of them. The ✕ next to the name stops watching. It is not remembered when you close the phone.

It does not work with WSL folders, because Windows does not report those changes. Use the live reload of your dev server there.

### Window

| Action | Where |
|---|---|
| Keep above other windows | *Siempre encima* |
| Minimize | − on the tag |
| Close | ✕ on the tag, Ctrl+W. The session is kept |

## 6. Appearance

| Action | Where | Applies to |
|---|---|---|
| Color | Eight colors and one of your choice | This phone |
| *Transparencia* | Slider. Needs the Windows transparency effects | Every phone |
| Theme: *Automático*, *Claro* or *Oscuro* | Colors card | Every phone and the page: it changes `prefers-color-scheme` |
| See the version | At the bottom of the same card | |
| Rename | Click the name on the tag. Enter or leaving the field saves, Esc cancels. Up to 40 characters | This phone |

## 7. Permissions, GPS and page dialogs

### Site permissions

*Permisos* opens those of the site on screen. They are stored per site and per phone.

| Permission | Options |
|---|---|
| Location, notifications, camera, microphone and clipboard | *Preguntar* (ask), *Permitir* (allow) or *Bloquear* (block) |

- *Preguntar todo* forgets every decision for the site.
- *Recargar* makes the page read its permissions again.
- When the page asks for a permission, the question appears inside the phone. The answer lasts until the page reloads, unless you turn on *No volver a preguntar*.
- Over `http://` outside `localhost`, the browser denies location, camera and microphone, as on a real phone.

### GPS

| Mode | What the page gets |
|---|---|
| *Real* | The location of this computer |
| *Simulado* | The coordinates you type, such as `-33.4489, -70.6693`, with an accuracy of 10 m |
| *Sin señal* | A position unavailable error, even with permission |

GPS does not replace the permission: the page still needs it.

### Dialogs

`alert()`, `confirm()`, `prompt()` and the warning about unsaved changes are drawn inside the phone. The page is frozen until you answer. Enter accepts and Esc cancels.

## 8. Several phones

### Clone

*Clonar*, Ctrl+D or the + on the *Teléfonos* card. Pick a name, a color and where the session starts:

| Option | What it copies |
|---|---|
| *Con esta sesión* | Every cookie, the permissions and, for the open site, `localStorage`, `sessionStorage` and IndexedDB |
| *Desde cero* | Nothing, like a new phone |

Caches and service workers are not copied. If something could not be copied, the clone says so when it opens.

### Manage

| Action | Where | Effect |
|---|---|---|
| Bring to the front or open | Click the phone on the *Teléfonos* card | |
| Edit name and color | Pencil | |
| Delete a clone | Bin, with a confirmation | Removes the phone and its session from disk. It cannot be undone |

### Group actions

They appear with two or more phones open.

| Action | Effect |
|---|---|
| *Alinear* | Lines them up at their current size, and only shrinks them if they do not fit. Uses several rows when that makes them larger |
| *Ajustar* | In a line, all at the same scale and as large as they fit |
| *Minimizar* | Minimizes all of them. When one comes back, all do |
| *Mantener juntos* | Moving, resizing or minimizing one does it to all. Remembered when you close MWAT |

## 9. Sharing touches and text

*Compartir toques y texto* switch on the *Teléfonos* card. It is independent of *Mantener juntos*. While it is on, a link shows on every tag, and pressing it turns sharing off. It also turns off when you close MWAT.

You can use any of the phones: the others follow. Minimized ones do not take part.

| Shared | How |
|---|---|
| Taps, long presses and drags | On the same element, not the same position, when the finger lifts |
| Scrolling | The same proportion of the way |
| Text, delete, Enter, Tab and paste | In the same field. At the end the value is compared, and corrected if it differs |
| Lists, dates, colors and sliders | The chosen value is copied |
| Address, back, forward and reload | The same on all |
| Answers to dialogs | If the other phone shows the same dialog |

Permissions, files, two-finger zoom and anything inside cross-origin iframes are not shared.

**How the element is recognized:** by a unique `id`; otherwise by `data-testid`, `data-test`, `data-cy`, `name`, `aria-label`, `href`, `placeholder` or `for`; otherwise by its place on the page and its text. Adding a `data-testid` is the safest way to get a match.

**If it does not appear:** the phone waits up to 2.5 seconds, touches nothing and says so: «Aquí no está «Pagar»» ("Pagar" is not here).

**Privacy:** what you type goes from one phone to another in memory only. It is not stored or logged. Passwords only travel between phones with the same site open.

## 10. Performance

The *Rendimiento* card measures every load. *Medir sin caché* reloads the page and measures from scratch.

| Value | Meaning |
|---|---|
| *Se ve en* | LCP: when the main content appears. *Rápida* (fast) up to 2.5 s, *Regular* up to 4 s and *Lenta* (slow) from there |
| *Carga en* | Without an LCP, when loading finished |
| HTML, CSS, JavaScript, *Imágenes* and *APIs* | Busy time and weight of each type. Two downloads at once do not count twice. The bar shows when it happened |
| *API típica*, *Más lenta* and *Con error* | Typical, slowest and failed `fetch` and XHR calls. Pressing the slowest opens the inspector |

## 11. Inspector

A separate window for each phone. *Inspector* or F12.

### APIs

| Action | Effect |
|---|---|
| Filter | By URL, method or status, and by type: APIs only, failed, all, HTML, JavaScript, CSS or images |
| Pick a request | Shows *Respuesta* (response), *Enviado* (payload) and *Cabeceras* (headers). ↑ and ↓ move between requests, and Esc closes the detail |
| *Copiar* | Copies what is on screen |
| *cURL* | Copies the request as a command for a POSIX shell, such as Git Bash or WSL |

It keeps the last 1000 requests. Cross-origin iframes and service workers are not included: use the DevTools for those.

### Console and data

| Tab | What it does |
|---|---|
| *Consola* | Messages and errors from the page. Run JavaScript at the bottom, where ↑ and ↓ bring back what you typed |
| *Datos* | Cookies, `localStorage` and `sessionStorage` of the site, read-only |

### Top bar

| Control | Effect |
|---|---|
| *Elementos y CSS* | Opens the full Chromium DevTools, Ctrl+Shift+I |
| *Conservar* | Keeps the list when another page opens |
| Bin | Clears the lists |
| Pin | Keeps the inspector above other windows |

## 12. Screenshots and videos

### Screenshot

*Captura* saves a PNG of what is on screen, with the frame and at the device's resolution. It asks where to save it.

### Record a video

1. Open the page and press *Grabar*. The cards close.
2. Use the phone. The tag shows the time.
3. Press *Terminar* on the tag.
4. Choose the options and press *Guardar video*. You can save another version of the same recording.

| Option | Values |
|---|---|
| *Formato* | *Vertical*, 1080 × 1920, or *Horizontal*, 1920 × 1080 |
| *Fondo* (background) | *Con color*, *Claro* or *Oscuro* |
| *Acercarse a cada toque* (zoom in on taps) | On or off |
| *Quitar las pausas* (cut the pauses) | On or off |
| *Guardar también un GIF* (also save a GIF) | On or off, at 360 × 640 or 640 × 360 |

The result is an MP4 at 60 frames per second, without sound, in the `MWAT` folder of your videos. A recording lasts 15 minutes at most.

## 13. AI control (MCP)

MWAT is an [MCP](https://modelcontextprotocol.io) server over standard input and output. The command is `mwat.exe mcp`. If the app is closed, the first call opens it.

### Connect

*Claude*, on the cards.

| Program | How |
|---|---|
| Claude Code | *Conectar*. By hand: `claude mcp add --scope user mwat -- "path\mwat.exe" mcp` |
| Claude Code in WSL | *Conectar*, on the entry named after your Linux. It has to be running |
| Claude Desktop | *Crear extensión* leaves `MWAT.mcpb` in Downloads. Drag it onto the Claude window and press Install |
| Others | *Copiar configuración* |

While the AI works, the tag says what it is doing. *Detener* rejects all its actions until you press *Reanudar*.

### Conventions

- **`phone`**: almost every tool takes it. It is the name of the phone and defaults to the main one.
- **Target**: visible text (`Sign in`), a ref from `read` (`e45`), `css=<selector>`, or `x,y` from a screenshot. When names repeat, `inside` says where to look.
- **`screenshot: true`**: on the actions that accept it, adds a screenshot of the result.
- Actions wait for loading screens to go and for the page to settle. Then they report what changed: address, API calls, messages, errors and questions, or that nothing happened.

### Phones and conditions

| Tool | What it does | Own parameters |
|---|---|---|
| `phones` | Lists the phones, their state and their page | |
| `open_phone` | Opens a closed one | `url` |
| `clone_phone` | Clones | `name`, `session`, `tone`, `url` |
| `arrange_phones` | Arranges the open phones | `layout` (`align`, `fit`, `minimize`, `restore`), `window_zoom`, `group`, `share` |
| `close_phone` | Closes it and keeps the session | |
| `delete_phone` | Deletes a clone and its session | `phone` |
| `configure` | Changes model, orientation, network, theme, window or name | `device`, `width`, `height`, `pixel_ratio`, `landscape`, `full_screen`, `theme`, `network` (`online`, `4g`, `slow3g`, `offline`), `window_zoom`, `on_top`, `cards`, `watch`, `name`, `tone` |
| `permissions` | Reads or changes permissions and GPS | `location`, `notifications`, `camera`, `microphone`, `clipboard` (`ask`, `allow`, `block`), `gps`, `reload` |

### Use the page

| Tool | What it does | Own parameters |
|---|---|---|
| `navigate` | Opens an address or moves through the history | `url`, `action` (`back`, `forward`, `reload`, `hard_reload`) |
| `tap` | Taps, double taps or long presses | `target`, `inside`, `double`, `hold_ms` |
| `type` | Types, picks from lists and sets dates, times and colors | `text`, `into`, `inside`, `append`, `submit` |
| `press` | Presses a key or combination | `key`, `times` |
| `scroll` | Scrolls or brings an element into view | `to`, `direction`, `amount`, `inside` |
| `drag` | Drags from one place to another | `from`, `to`, `hold_ms`, `duration_ms` |
| `pinch` | Two-finger zoom | `scale`, `at` |
| `wait` | Waits for a text, for it to go, for an address or for a time | `text`, `gone`, `url`, `seconds`, `timeout` |
| `dialog` | Answers a dialog or a permission request | `accept`, `text`, `remember` |
| `upload` | Gives files to a field | `target`, `files` |

### Look and review

| Tool | What it does | Own parameters |
|---|---|---|
| `read` | The page as text, with refs | `find`, `limit` |
| `screenshot` | Captures the page, an area or the whole phone | `target`, `area`, `full_page`, `frame`, `save`, `overwrite` |
| `console` | Messages and errors | `errors`, `find`, `limit` |
| `network` | Requests, or one in detail | `request`, `find`, `kind`, `failed`, `limit`, `full` |
| `storage` | Cookies and stored data | `find`, `full` |
| `clear_site_data` | Deletes everything the site stored and reloads | |
| `performance` | LCP, FCP, layout shift, blocked time, weight and APIs | `reload` |
| `check` | Common mobile problems: sideways overflow, small buttons, tiny text, broken images | |
| `evaluate` | Runs JavaScript in the page | `code` |
| `cdp` | Calls any Chrome DevTools Protocol method | `method`, `params` |

### Record

| Tool | What it does | Own parameters |
|---|---|---|
| `record_start` | Starts recording up to three phones | `phones`, `chapter`, `hide` |
| `chapter` | Splits into chapters, repeats one, pauses or discards the take | `name`, `phones`, `pause`, `discard` |
| `caption` | Writes a caption next to the phone | `text`, `seconds` |
| `camera` | Moves the camera closer to an element, an area or a phone | `target`, `area` |
| `record_stop` | Stops and edits the video. Can be repeated with other options | `save`, `overwrite`, `format`, `zoom`, `quality`, `chapters`, `background`, `gif`, `real_time`, `discard` |
| `video_frame` | Shows one moment of the last video | `second`, `save`, `overwrite` |

### Several at once

`batch` runs a list of `steps`, each with a `tool` and its `args`, and stops at the first that fails.

The full description of every parameter is in [`tools.json`](../src-tauri/src/agent/tools.json), which is exactly what the AI receives.

## 14. Files and variables

| Path | Contents |
|---|---|
| `%LOCALAPPDATA%\dev.mwat.app\phones.json` | Phones, settings and recent addresses |
| `%LOCALAPPDATA%\dev.mwat.app\cookies` | Cookies without an expiry date for each phone, encrypted with your Windows account |
| `%LOCALAPPDATA%\dev.mwat.app` | Also the browser profiles, with the rest of each session |
| `MWAT` folder in your videos | Videos and GIFs |

| Variable | Effect |
|---|---|
| `MWAT_HOME` | Uses another data folder, to test without touching yours |
| `MWAT_SOLID` | Turns the glass off |

Screenshots, videos, cookies and cURL commands can contain private data. Check them before you share them.
