<img src="icon.svg" width="96" align="right" alt="">

# MWAT

**Mobile Web App Tester.** Otro proyecto de *AI slop* que resuelve un problema inexistente.

[Read it in English](README.md) · [Manual de acciones](docs/manual.es.md) · [Video de demostración](https://github.com/Minnemann-dev/mwat/releases/download/v0.5.1/MWAT-demo.mp4)

Chrome lo hace desde hace años: aprietas F12, tocas el icono del teléfono y eliges un dispositivo. Es gratis, ya lo tienes instalado y lo hizo gente a la que le pagan por eso.

MWAT son 12.000 líneas de código que te ahorran esos dos clics. El teléfono flota sobre el escritorio y tiene un marco bonito. Está hecho en Rust, así que al menos es *slop* con la memoria casi segura.

![Un teléfono con una web, flotando sobre el escritorio, rodeado de tarjetas de cristal para el dispositivo, la red, los tonos y el rendimiento](docs/cards.jpg)

## En video

[![Tres dispositivos con la misma tienda de tazas: lo que se toca en uno se repite en los otros](docs/video.jpg)](https://github.com/Minnemann-dev/mwat/releases/download/v0.5.1/MWAT-demo.mp4)

Cuatro minutos y medio, con música: qué hace, tres cuentas a la vez y una prueba de responsividad en tres pantallas. La tienda es inventada. El entusiasmo también.

## Qué hace

- **Un teléfono y nada más.** Sin ventana ni barra de herramientas. Solo el teléfono sobre el escritorio con tu web dentro, y una etiqueta encima con su nombre, minimizar y cerrar. Los clics de fuera llegan a lo que haya detrás.
- **Opciones solo cuando las pides.** El botón lateral abre tarjetas de cristal alrededor: dispositivo, red, tamaño, tonos y cuánta transparencia aguantas. Lo aprietas otra vez y desaparecen, que es lo mejor que hacen.
- **Clones.** Abre el mismo sitio en varios teléfonos, cada uno con su sesión, su nombre y su color. Sé el admin, el cliente y el usuario que lo rompe todo, a la vez.
- **Rendimiento de un vistazo.** Cuánto tarda en verse la página, qué tardaron el HTML, el CSS, el JavaScript, las imágenes y las APIs, y a qué API echarle la culpa.
- **Un inspector.** Llamadas a APIs con cabeceras, payload, respuesta y cURL; consola, cookies y datos guardados. Las DevTools completas de Chromium están a un botón, porque ese problema también estaba resuelto.
- **Capturas con el marco**, para convencer al cliente de que la web está lista.
- **Videos de demostración.** Aprietas grabar, usas el teléfono y aprietas terminar. Sale un MP4 con el marco, los toques, acercamientos suaves y sin pausas incómodas, y un GIF si lo quieres.
- **Permisos y GPS.** Permite, bloquea u olvida la ubicación, la cámara y lo demás, sitio por sitio. Pon el teléfono en Tokio, o quítale la señal y mira cómo se las arregla tu app.
- **Un rebaño.** Con varios teléfonos abiertos puedes alinearlos, ajustarlos a la pantalla, minimizarlos todos o mantenerlos juntos: al mover o agrandar uno, se hace con todos.
- **Toques compartidos.** Lo que tocas, arrastras o escribes en un teléfono se repite en los demás, sobre el mismo elemento aunque sean de otro modelo. Un solo error, en todas las pantallas a la vez.
- **Una IA puede manejarlo.** Está más abajo. Iba a pasar igual.

Trae iPhone, Galaxy, Pixel, Redmi y iPad mini, o la medida que escribas.

![El inspector junto al teléfono, con una lista de llamadas a APIs y una respuesta en JSON](docs/inspector.jpg)

## Que lo haga Claude

MWAT también es un servidor [MCP](https://modelcontextprotocol.io), así que una IA puede usar el teléfono: abrir páginas, tocar, escribir, desplazarse, hacer zoom, sacar capturas, leer la consola y las llamadas a APIs, cambiar de dispositivo, de red o de permisos, clonar teléfonos y grabar el resultado. Ahora el *slop* se prueba solo.

> Prueba el registro en localhost:3000 con la ubicación bloqueada y graba una demo de 20 segundos de cuando todo sale bien.

![Demo grabada con MWAT: un teléfono pide un café mientras los rótulos explican cada paso](docs/demo.gif)

Ese café lo pidió un script, con las mismas herramientas que recibe Claude. Nadie lo editó.

**Claude Code.** Instala MWAT, abre las tarjetas, aprieta *Claude* y luego *Conectar*. Eso es todo. O usa el plugin, que añade las skills `/mwat:test` y `/mwat:demo`:

```
claude plugin marketplace add Minnemann-dev/mwat
claude plugin install mwat@mwat
```

**Claude Code dentro de WSL.** Tiene su propia configuración, así que también tiene su propio botón: con Linux en marcha, aparece como *Claude Code en Ubuntu*, o como se llame el tuyo. Las rutas de Linux funcionan al guardar.

**Claude Desktop.** En el mismo sitio, *Crear extensión*. Genera el archivo `MWAT.mcpb`: arrástralo a la ventana de Claude y pulsa Instalar.

**Cualquier otra que hable MCP.** *Copiar configuración*, y pégala donde la pida tu herramienta. El comando es `mwat.exe mcp`. De verdad solo está probado con Claude Code; la extensión de Claude Desktop pasa su validador, que es lo que dicen todas antes de fallar.

**Los toques son de fiar.** Antes de tocar espera a que se vaya la pantalla de carga y a que el botón deje de moverse, comprueba qué quedó bajo el dedo, y lo dice si no pasó nada. Es más de lo que hacen muchas personas.

**Los videos se corrigen.** Una demo larga se graba por capítulos: si uno sale mal se repite solo ese, y todo se exporta unido. La cámara se acerca a los avisos y errores nuevos el tiempo que se tarda en leerlos, puede destacar un teléfono entre varios, y las barras de depuración se pueden esconder.

Mientras la IA trabaja, la cápsula sobre el teléfono dice qué está haciendo, y *Detener* la detiene. La IA usa el mismo teléfono que tú, con tus sesiones dentro. Si eso te preocupa, bien: dale un clon que empiece desde cero.

## ¿Deberías usarlo?

| Si quieres | Usa |
|---|---|
| Ver cómo queda tu web en un teléfono | Las DevTools de Chrome. En serio |
| Saber por qué falla en Safari | Un iPhone de verdad. Esto es Chromium disfrazado de iPhone |
| Estar en tres cuentas a la vez | Está bien, MWAT |
| Que una IA recorra tu web mientras vas por un café | MWAT, por desgracia |
| Mirar un teléfono en la pantalla con otro en la mano | MWAT. Sin juzgar |

## Instalar

Necesitas Windows 11. Descarga el instalador desde [Releases](https://github.com/Minnemann-dev/mwat/releases/latest) y ábrelo. No está firmado, porque los certificados cuestan plata y esto es gratis, así que Windows puede avisarte de un editor desconocido: *Más información* y luego *Ejecutar de todas formas*. Si prefieres no confiar en el .exe de un desconocido, buen instinto.

Para compilarlo por tu cuenta, como hacían nuestros antepasados, instala [Rust](https://rustup.rs) con las herramientas MSVC y [Node](https://nodejs.org), que solo ejecuta la herramienta de compilación.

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
| Alinear, ajustar o minimizar todos | Tarjeta *Teléfonos*, con dos o más abiertos | |
| Moverlos y agrandarlos como uno solo | *Mantener juntos* | |
| Tocar y escribir en todos a la vez | *Compartir toques y texto* | |
| Saber qué versión tienes | Al pie de la tarjeta de los tonos | |
| Grabar un video | *Grabar*, y *Terminar* sobre el teléfono | |
| Abrir el inspector, o las DevTools completas | *Inspector* | F12, Ctrl+Mayús+I |
| Cambiarle el nombre | Clic en el nombre, sobre el teléfono | |
| Minimizar o cerrar | − y ✕ sobre el teléfono | Ctrl+W cierra |

Cada acción, con sus opciones, valores y límites, está en el [manual](docs/manual.es.md).

**Los clones** pueden empezar con tu sesión actual o desde cero. Lo primero copia todas las cookies y, del sitio abierto, localStorage, sessionStorage e IndexedDB. Al cerrar un clon su sesión se conserva; al borrarlo se elimina del disco.

**Compartir toques y texto** busca en cada teléfono el mismo elemento, no la misma posición. Si no está, ese teléfono no toca nada y lo dice. También se comparten el desplazamiento, la dirección, atrás, recargar y las respuestas a los avisos de la página; no los permisos, los archivos ni los iframes de otros dominios. Las contraseñas solo pasan entre teléfonos con el mismo sitio abierto, y nada de lo escrito se guarda. Mientras está activo se ve un enlace junto al nombre: al pulsarlo se apaga. También se apaga al cerrar la app.

**El rendimiento** usa el LCP, el momento en que aparece el contenido principal, con los [límites de Google](https://web.dev/articles/defining-core-web-vitals-thresholds): rápida hasta 2,5 segundos y lenta desde 4.

## Límites

Esta es la parte seria.

- El motor es Chromium. Simula la pantalla, el táctil y el user agent, **no los fallos que solo existen en Safari**.
- La altura de las barras del navegador es aproximada. En un teléfono cambia con la versión y al desplazarse.
- Los videos no tienen sonido.
- La recarga al guardar no funciona con carpetas dentro de WSL: Windows no se entera de esos cambios. La de tu servidor de desarrollo, sí.
- Los enlaces que abren otra pestaña o ventana se cargan en el mismo teléfono. Los inicios de sesión que dependen de una ventana emergente pueden fallar.
- La lista de APIs no incluye iframes de otros dominios ni service workers. Las DevTools completas sí.
- Los clones no copian la caché ni los service workers. Si tu servidor admite una sola sesión por cuenta, el clon puede cerrar la original.
- `sessionStorage` se pierde al cerrar un teléfono, como en cualquier navegador.
- El cristal necesita Windows 11 con los efectos de transparencia activados. Si no, las tarjetas son opacas. El tema oscuro oscurece lo que haya detrás si es muy claro, y el claro lo aclara si es oscuro: así se lee el texto con cualquier transparencia. Nadie lo ha probado en Windows 10.
- Las capturas, los videos, las cookies y los comandos *cURL* pueden contener datos privados. Mira antes de pegar.

## Desarrollo

```powershell
cd src-tauri; cargo run          # abrir la app
cd src-tauri; cargo test         # pruebas
node test/plan.mjs               # posiciones del teléfono y las tarjetas
node test/look.mjs               # contraste del texto en todos los tonos (usa Edge)
node test/timeline.mjs           # cómo se edita una grabación
node test/video.mjs              # archivos MP4 y GIF (usa Edge)
node test-site/server.mjs        # sitio de prueba en http://localhost:4599
```

Para añadir un teléfono, agrega una línea en `src-tauri/src/devices.rs`.

El sitio se carga en un webview sin permisos sobre la app. Cada comando nuevo debe declararse en `src-tauri/build.rs` y en `src-tauri/capabilities/`; si no, nada puede llamarlo.

Las herramientas de la IA se describen en `src-tauri/src/agent/tools.json` y sus skills están en `claude/skills`.

Los ajustes y las sesiones están en `%LOCALAPPDATA%\dev.mwat.app`. Con la variable `MWAT_HOME` se usa otra carpeta, para no tocar la tuya; `MWAT_SOLID` apaga el cristal.

## Licencia

[MIT](LICENSE). La tipografía Inter y los iconos Lucide conservan sus licencias, en `ui/licenses`.

iPhone, Galaxy, Pixel y los demás son marcas de sus dueños, que no tienen nada que ver con esto y seguramente prefieren que siga así.
