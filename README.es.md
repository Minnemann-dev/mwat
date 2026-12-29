<img src="icon.svg" width="96" align="right" alt="">

# MWAT

**Mobile Web App Tester.** Otro proyecto de *AI slop* que resuelve un problema inexistente.

[Read it in English](README.md)

Chrome lo hace desde hace años: aprietas F12, tocas el iconito del teléfono y eliges un dispositivo. Es gratis, ya lo tienes instalado y lo hizo gente a la que le pagan por eso.

MWAT son 5.000 líneas de código que te ahorran esos dos clics. El teléfono flota sobre el escritorio y tiene un marco bonito. Está hecho en Rust, así que al menos es *slop* con la memoria casi segura.

![Un teléfono con una web, flotando sobre el escritorio, rodeado de tarjetas de cristal para el dispositivo, la red, los tonos y el rendimiento](docs/cards.jpg)

## Qué hace

- **Un teléfono y nada más.** Sin ventana, sin barra de título, sin botones. Solo el teléfono sobre el escritorio con tu web dentro. Los clics de fuera llegan a lo que haya detrás.
- **Opciones solo cuando las pides.** El botón lateral abre tarjetas de cristal alrededor: dispositivo, red, tamaño, tonos. Lo aprietas otra vez y desaparecen, que es lo mejor que hacen.
- **Clones.** Abre el mismo sitio en varios teléfonos, cada uno con su sesión, su nombre y su color. Sé el admin, el cliente y el usuario que lo rompe todo, a la vez.
- **Rendimiento de un vistazo.** Cuánto tarda en verse la página, qué tardaron el HTML, el CSS, el JavaScript, las imágenes y las APIs, y a qué API echarle la culpa.
- **Un inspector.** Llamadas a APIs con cabeceras, payload, respuesta y cURL; consola, cookies y datos guardados. Las DevTools completas de Chromium están a un botón, porque ese problema también estaba resuelto.
- **Capturas con el marco**, para convencer al cliente de que la web está lista.

Trae iPhone, Galaxy, Pixel, Redmi y iPad mini, o la medida que escribas.

![El inspector junto al teléfono, con una lista de llamadas a APIs y una respuesta en JSON](docs/inspector.jpg)

## ¿Deberías usarlo?

| Si quieres | Usa |
|---|---|
| Ver cómo queda tu web en un teléfono | Las DevTools de Chrome. En serio |
| Saber por qué falla en Safari | Un iPhone de verdad. Esto es Chromium disfrazado de iPhone |
| Estar en tres cuentas a la vez | Está bien, MWAT |
| Mirar un teléfono en la pantalla con otro en la mano | MWAT. Sin juzgar |

## Instalar

Necesitas Windows 11, [Rust](https://rustup.rs) con MSVC y [Node](https://nodejs.org), que solo ejecuta la herramienta de compilación. Todavía no hay descarga: se compila en casa, como hacían nuestros ancestros.

```powershell
git clone https://github.com/Minnemann-dev/mwat
cd mwat
npx @tauri-apps/cli build    # el instalador queda en src-tauri/target/release/bundle/nsis
```

Para probarlo sin instalar, ejecuta `cargo run` dentro de `src-tauri`.

## Cómo se usa

Escribe una dirección. Para un proyecto local basta el puerto: `3000` abre `http://localhost:3000`.

| Para | Mouse | Teclado |
|---|---|---|
| Cambiar la dirección | Barra del navegador del teléfono, o botón izquierdo del marco | Ctrl+L |
| Mostrar u ocultar las tarjetas | Botón derecho del marco, o clic derecho en el marco | F9 |
| Mover el teléfono | Arrastrar el marco | |
| Girar | *Girar* | F8 |
| Recargar, o sin caché | Botón de recargar | F5, Ctrl+F5 |
| Pantalla completa, como una web instalada | *Pantalla completa* | F11 |
| Agrandar, achicar o ajustar a la pantalla | *Tamaño* | Ctrl con +, − o 0 |
| Clonar | *Clonar* | Ctrl+D |
| Abrir el inspector, o las DevTools completas | *Inspector* | F12, Ctrl+Mayús+I |
| Cerrar | ✕ sobre el teléfono | Ctrl+W |

**Los clones** pueden empezar con tu sesión actual o desde cero. Lo primero copia todas las cookies y, del sitio abierto, localStorage, sessionStorage e IndexedDB. Al cerrar un clon su sesión se conserva; al borrarlo se elimina del disco.

**El rendimiento** usa el LCP, el momento en que aparece el contenido principal, con los [límites de Google](https://web.dev/articles/defining-core-web-vitals-thresholds): rápida hasta 2,5 segundos y lenta desde 4.

## Límites

Esta es la parte seria.

- El motor es Chromium. Simula la pantalla, el táctil y el user agent, **no los fallos que solo existen en Safari**.
- La altura de las barras del navegador es aproximada. En un teléfono cambia con la versión y al desplazarse.
- Los enlaces que abren otra pestaña o ventana se cargan en el mismo teléfono. Los inicios de sesión que dependen de una ventana emergente pueden fallar.
- La lista de APIs no incluye iframes de otros dominios ni service workers. Las DevTools completas sí.
- Los clones no copian la caché ni los service workers. Si tu servidor admite una sola sesión por cuenta, el clon puede cerrar la original.
- `sessionStorage` se pierde al cerrar un teléfono, como en cualquier navegador.
- El cristal necesita Windows 11 con los efectos de transparencia activados. Si no, las tarjetas son opacas. Nadie lo ha probado en Windows 10.
- Las capturas, las cookies y los comandos *cURL* pueden contener datos privados. Mira antes de pegar.

## Desarrollo

```powershell
cd src-tauri; cargo run          # abrir la app
cd src-tauri; cargo test         # pruebas
node test/plan.mjs               # posiciones del teléfono y las tarjetas
node test/look.mjs               # contraste del texto en todos los tonos (usa Edge)
node test-site/server.mjs        # sitio de prueba en http://localhost:4599
```

Para añadir un teléfono, agrega una línea en `src-tauri/src/devices.rs`.

El sitio se carga en un webview sin permisos sobre la app. Cada comando nuevo debe declararse en `src-tauri/build.rs` y en `src-tauri/capabilities/`; si no, nada puede llamarlo.

Los ajustes y las sesiones están en `%LOCALAPPDATA%\dev.mwat.app`. Con la variable `MWAT_HOME` se usa otra carpeta, para no tocar la tuya; `MWAT_SOLID` apaga el cristal.

## Licencia

[MIT](LICENSE). La tipografía Inter y los iconos Lucide conservan sus licencias, en `ui/licenses`.

iPhone, Galaxy, Pixel y los demás son marcas de sus dueños, que no tienen nada que ver con esto y seguramente prefieren que siga así.
