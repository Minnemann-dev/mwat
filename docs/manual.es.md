# Manual de acciones de MWAT

Referencia técnica de todo lo que hace MWAT 0.5.1: cómo se ejecuta cada acción, qué efecto tiene y dónde está su límite. Para una presentación con menos tablas y más sarcasmo, está el [README](../README.es.md).

[Read it in English](manual.md)

**Contenido**

1. [Conceptos](#1-conceptos)
2. [Atajos de teclado](#2-atajos-de-teclado)
3. [Navegar](#3-navegar)
4. [Dispositivo y pantalla](#4-dispositivo-y-pantalla)
5. [Red, recarga y ventana](#5-red-recarga-y-ventana)
6. [Aspecto](#6-aspecto)
7. [Permisos, GPS y avisos de la página](#7-permisos-gps-y-avisos-de-la-página)
8. [Varios teléfonos](#8-varios-teléfonos)
9. [Compartir toques y texto](#9-compartir-toques-y-texto)
10. [Rendimiento](#10-rendimiento)
11. [Inspector](#11-inspector)
12. [Capturas y videos](#12-capturas-y-videos)
13. [Control por IA (MCP)](#13-control-por-ia-mcp)
14. [Archivos y variables](#14-archivos-y-variables)

## 1. Conceptos

| Elemento | Qué es |
|---|---|
| **Teléfono** | Una ventana sin bordes con un marco y un sitio dentro. El primero se llama *Principal* y no se puede borrar |
| **Clon** | Otro teléfono, con su propia sesión, nombre, color y configuración |
| **Etiqueta** | La cápsula sobre el teléfono: nombre, enlace de toques compartidos, minimizar y cerrar. Siempre está a la vista |
| **Tarjetas** | Las opciones alrededor del teléfono. Se abren y cierran con el botón del borde derecho, con F9 o con clic derecho en el marco. Esc las cierra |
| **Botón izquierdo del marco** | Abre la pantalla para cambiar la dirección |

El teléfono se mueve arrastrando el marco o la etiqueta. Los clics fuera de él llegan a lo que haya detrás.

Solo hay una copia de MWAT en marcha: al abrirlo otra vez, muestra el teléfono principal. Al cerrar el último teléfono, el programa termina.

## 2. Atajos de teclado

Funcionan con el foco en el sitio o en la interfaz.

| Atajo | Acción |
|---|---|
| Ctrl+L | Cambiar la dirección |
| F5, Ctrl+R | Recargar |
| Ctrl+F5, Mayús+F5, Ctrl+Mayús+R | Recargar sin caché |
| F8 | Girar |
| F9 | Mostrar u ocultar las tarjetas |
| F11 | Pantalla completa |
| F12 | Abrir el inspector |
| Ctrl+Mayús+I | Abrir las DevTools de Chromium |
| Ctrl y +, Ctrl y − | Agrandar o achicar el teléfono un 10 % |
| Ctrl+0 | Ajustar el teléfono a la pantalla |
| Ctrl+D | Clonar |
| Ctrl+W | Cerrar el teléfono |
| Esc | Cerrar lo que esté abierto dentro del teléfono o, si no hay nada, las tarjetas |

## 3. Navegar

### Abrir una dirección

Ctrl+L, la barra del navegador simulado, el botón izquierdo del marco o el campo bajo el teléfono cuando las tarjetas están abiertas.

| Se escribe | Se abre |
|---|---|
| `3000` o `:3000` | `http://localhost:3000` |
| `5173/login` | `http://localhost:5173/login` |
| `localhost`, `*.localhost`, `*.local` o una IP, con puerto o sin él | Con `http://` |
| `ejemplo.com/ruta` | Con `https://` |
| `http://…` o `https://…` | Tal cual |

Otros esquemas, como `ftp:` o `file:`, se rechazan. La pantalla de dirección recuerda las 12 últimas y muestra hasta 8, que se filtran al escribir y se recorren con ↑ y ↓.

Los certificados no válidos solo se aceptan en este equipo y en la red local (`localhost`, `*.local`, `*.test` e IP privadas).

### Atrás, adelante y recargar

| Acción | Dónde |
|---|---|
| Atrás y adelante | Flechas del navegador simulado, si el modelo las tiene, o de la barra bajo el teléfono |
| Recargar | Botón de la barra, F5 |
| Recargar sin caché | Ctrl+F5, o *Medir sin caché* en la tarjeta *Rendimiento* |

Los enlaces que abrirían otra pestaña o ventana se cargan en el mismo teléfono.

## 4. Dispositivo y pantalla

### Cambiar de modelo

Tarjeta *Dispositivo*. Cambia el tamaño, la densidad, el user agent, el táctil y el marco, y recarga la página.

| Modelo | Identificador | Pantalla | Página en vertical | Página en horizontal | Densidad |
|---|---|---|---|---|---|
| iPhone 16 Pro Max | `iphone-16-pro-max` | 440 × 956 | 440 × 760 | 832 × 369 | 3 |
| iPhone 16 Pro | `iphone-16-pro` | 402 × 874 | 402 × 678 | 750 × 331 | 3 |
| iPhone 15 | `iphone-15` | 393 × 852 | 393 × 659 | 734 × 322 | 3 |
| iPhone SE | `iphone-se` | 375 × 667 | 375 × 553 | 667 × 325 | 2 |
| Galaxy S24 Ultra | `galaxy-s24-ultra` | 384 × 832 | 384 × 716 | 760 × 276 | 3,75 |
| Galaxy S24 | `galaxy-s24` | 360 × 780 | 360 × 664 | 708 × 252 | 3 |
| Galaxy A54 | `galaxy-a54` | 412 × 892 | 412 × 776 | 820 × 304 | 2,625 |
| Pixel 9 Pro | `pixel-9-pro` | 427 × 952 | 427 × 832 | 872 × 319 | 3 |
| Pixel 8 | `pixel-8` | 412 × 915 | 412 × 795 | 835 × 304 | 2,625 |
| Redmi Note 13 | `redmi-note-13` | 393 × 873 | 393 × 757 | 801 × 285 | 2,75 |
| iPad mini | `ipad-mini` | 744 × 1133 | 744 × 1039 | 1133 × 650 | 2 |
| A medida | `custom` | Ancho de 200 a 2000, alto de 200 a 3000 | Igual que la pantalla | Igual que la pantalla | De 1 a 4 |

Las medidas están en píxeles CSS. *Página* es lo que queda libre con las barras del navegador a la vista. Su altura es aproximada.

### Vista, orientación y tamaño

| Acción | Dónde | Efecto |
|---|---|---|
| Girar | *Girar*, F8 | Cambia entre vertical y horizontal sin recargar |
| Vista *Navegador* | Tarjeta de condiciones | Muestra las barras de Safari o Chrome |
| Vista *Pantalla completa* | La misma tarjeta, F11 | Quita las barras, como en una web instalada, y activa los márgenes `env(safe-area-inset-*)` |
| Tamaño | − y +, Ctrl con − o + | Del 40 al 150 %, en pasos de 10 |
| Ajustar | *Ajustar*, Ctrl+0 | El mayor tamaño que cabe en la pantalla |

El tamaño solo cambia cómo se ve el teléfono en tu escritorio: la página sigue midiendo lo mismo.

## 5. Red, recarga y ventana

### Simular la red

| Opción | Latencia | Bajada | Subida |
|---|---|---|---|
| Normal | Sin límite | Sin límite | Sin límite |
| 4G | 165 ms | 8,1 Mbit/s | 1,35 Mbit/s |
| 3G | 2000 ms | 400 kbit/s | 400 kbit/s |
| Sin red | Sin conexión | – | – |

Vale para un teléfono y vuelve a *Normal* al cerrarlo.

### Recargar al guardar

*Elegir carpeta* vigila esa carpeta y sus subcarpetas, y recarga la página 250 ms después del último cambio. No mira dentro de `node_modules`, `.git`, `target`, `dist`, `.next` ni `.cache`, salvo que elijas una de ellas. La ✕ junto al nombre deja de vigilar. No se recuerda al cerrar el teléfono.

No funciona con carpetas de WSL, porque Windows no avisa de esos cambios. Ahí sirve la recarga de tu servidor de desarrollo.

### Ventana

| Acción | Dónde |
|---|---|
| Mantener sobre las demás ventanas | *Siempre encima* |
| Minimizar | − de la etiqueta |
| Cerrar | ✕ de la etiqueta, Ctrl+W. La sesión se conserva |

## 6. Aspecto

| Acción | Dónde | Alcance |
|---|---|---|
| Tono | Ocho colores y uno a elección | Este teléfono |
| Transparencia | Control deslizante. Necesita los efectos de transparencia de Windows | Todos los teléfonos |
| Tema *Automático*, *Claro* u *Oscuro* | Tarjeta de los tonos | Todos los teléfonos y la página: cambia `prefers-color-scheme` |
| Ver la versión | Al pie de la misma tarjeta | |
| Cambiar el nombre | Clic en el nombre de la etiqueta. Enter o salir del campo guarda, Esc cancela. Hasta 40 caracteres | Este teléfono |

## 7. Permisos, GPS y avisos de la página

### Permisos del sitio

*Permisos* abre los del sitio que está a la vista. Se guardan por sitio y por teléfono.

| Permiso | Opciones |
|---|---|
| Ubicación, notificaciones, cámara, micrófono y portapapeles | *Preguntar*, *Permitir* o *Bloquear* |

- *Preguntar todo* olvida todas las decisiones del sitio.
- *Recargar* hace que la página lea los permisos de nuevo.
- Cuando la página pide un permiso, la pregunta aparece dentro del teléfono. La respuesta dura hasta recargar, salvo que marques *No volver a preguntar*.
- Con `http://` fuera de `localhost`, el navegador niega la ubicación, la cámara y el micrófono, igual que en un teléfono real.

### GPS

| Modo | Qué recibe la página |
|---|---|
| *Real* | La ubicación de este equipo |
| *Simulado* | Las coordenadas que escribas, como `-33.4489, -70.6693`, con 10 m de precisión |
| *Sin señal* | Un error de posición no disponible, aunque tenga permiso |

El GPS no sustituye al permiso: la página lo necesita igual.

### Avisos

`alert()`, `confirm()`, `prompt()` y el aviso al salir sin guardar se dibujan dentro del teléfono. Hasta que respondas, la página está detenida. Enter acepta y Esc cancela.

## 8. Varios teléfonos

### Clonar

*Clonar*, Ctrl+D o el + de la tarjeta *Teléfonos*. Se elige un nombre, un tono y de dónde parte la sesión:

| Opción | Qué copia |
|---|---|
| *Con esta sesión* | Todas las cookies, los permisos y, del sitio abierto, `localStorage`, `sessionStorage` e IndexedDB |
| *Desde cero* | Nada, como un teléfono nuevo |

No se copian la caché ni los service workers. Si algo no se pudo copiar, el clon lo dice al abrirse.

### Administrar

| Acción | Dónde | Efecto |
|---|---|---|
| Traer al frente o abrir | Clic en el teléfono, en la tarjeta *Teléfonos* | |
| Editar nombre y tono | Lápiz | |
| Borrar un clon | Papelera, con confirmación | Elimina el teléfono y su sesión del disco. No se puede deshacer |

### Acciones de grupo

Aparecen con dos o más teléfonos abiertos.

| Acción | Efecto |
|---|---|
| *Alinear* | Los pone en fila con su tamaño actual, y solo los achica si no caben. Usa varias filas cuando así se ven más grandes |
| *Ajustar* | En fila, todos a la misma escala y tan grandes como quepan |
| *Minimizar* | Minimiza todos. Al volver uno, vuelven todos |
| *Mantener juntos* | Mover, cambiar de tamaño o minimizar uno lo hace con todos. Se recuerda al cerrar |

## 9. Compartir toques y texto

Interruptor *Compartir toques y texto* de la tarjeta *Teléfonos*. Es independiente de *Mantener juntos*. Mientras está activo se ve un enlace en cada etiqueta, y al pulsarlo se apaga. También se apaga al cerrar MWAT.

Puedes usar cualquiera de los teléfonos: los demás lo siguen. Los minimizados no participan.

| Se comparte | Cómo |
|---|---|
| Toques, pulsaciones largas y arrastres | Sobre el mismo elemento, no en la misma posición, al levantar el dedo |
| Desplazamiento | La misma proporción del recorrido |
| Texto, borrar, Enter, Tab y pegar | En el mismo campo. Al terminar se compara el valor y se corrige si difiere |
| Listas, fechas, colores y deslizadores | Se copia el valor elegido |
| Dirección, atrás, adelante y recargar | Igual en todos |
| Respuestas a avisos | Si el otro teléfono muestra el mismo aviso |

No se comparten los permisos, los archivos, el zoom con dos dedos ni lo que está en iframes de otro dominio.

**Cómo se reconoce el elemento:** por un `id` único; si no, por `data-testid`, `data-test`, `data-cy`, `name`, `aria-label`, `href`, `placeholder` o `for`; si no, por su lugar en la página y su texto. Poner un `data-testid` es la forma más segura de que coincida.

**Si no aparece:** el teléfono espera hasta 2,5 segundos, no toca nada y avisa: «Aquí no está «Pagar»».

**Privacidad:** lo escrito pasa de un teléfono a otro solo en memoria, no se guarda ni se registra. Las contraseñas solo pasan entre teléfonos con el mismo sitio abierto.

## 10. Rendimiento

La tarjeta *Rendimiento* mide cada carga. *Medir sin caché* recarga la página y mide desde cero.

| Dato | Qué significa |
|---|---|
| *Se ve en* | LCP: cuándo aparece el contenido principal. *Rápida* hasta 2,5 s, *Regular* hasta 4 s y *Lenta* desde ahí |
| *Carga en* | Si no hay LCP, cuándo terminó de cargar |
| HTML, CSS, JavaScript, Imágenes y APIs | Tiempo ocupado y peso de cada tipo. Dos descargas a la vez no cuentan doble. La barra muestra cuándo ocurrió |
| *API típica*, *Más lenta* y *Con error* | Resumen de las llamadas `fetch` y XHR. Al pulsar la más lenta se abre el inspector |

## 11. Inspector

Ventana propia de cada teléfono. *Inspector* o F12.

### APIs

| Acción | Efecto |
|---|---|
| Filtrar | Por URL, método o estado, y por tipo: solo APIs, con error, todo, HTML, JavaScript, CSS o imágenes |
| Elegir una petición | Muestra *Respuesta*, *Enviado* y *Cabeceras*. ↑ y ↓ pasan de una a otra, y Esc cierra el detalle |
| *Copiar* | Copia lo que se ve |
| *cURL* | Copia la petición como comando para una terminal POSIX, como Git Bash o WSL |

Guarda las 1000 últimas peticiones. No incluye iframes de otros dominios ni service workers: esos se ven en las DevTools.

### Consola y datos

| Pestaña | Qué hace |
|---|---|
| *Consola* | Mensajes y errores de la página. Abajo se ejecuta JavaScript, y ↑ y ↓ recuperan lo ya escrito |
| *Datos* | Cookies, `localStorage` y `sessionStorage` del sitio, solo para leer |

### Barra superior

| Control | Efecto |
|---|---|
| *Elementos y CSS* | Abre las DevTools completas de Chromium, Ctrl+Mayús+I |
| *Conservar* | No borra la lista al abrir otra página |
| Papelera | Limpia las listas |
| Chincheta | Mantiene el inspector siempre encima |

## 12. Capturas y videos

### Captura

*Captura* guarda un PNG de lo que se ve, con el marco y a la resolución del dispositivo. Pregunta dónde guardarlo.

### Grabar un video

1. Abre la página y pulsa *Grabar*. Las tarjetas se cierran.
2. Usa el teléfono. La etiqueta muestra el tiempo.
3. Pulsa *Terminar* en la etiqueta.
4. Elige las opciones y pulsa *Guardar video*. Puedes guardar otra versión de la misma grabación.

| Opción | Valores |
|---|---|
| Formato | *Vertical*, 1080 × 1920, u *Horizontal*, 1920 × 1080 |
| Fondo | *Con color*, *Claro* u *Oscuro* |
| *Acercarse a cada toque* | Sí o no |
| *Quitar las pausas* | Sí o no |
| *Guardar también un GIF* | Sí o no, a 360 × 640 o 640 × 360 |

El resultado es un MP4 a 60 cuadros por segundo, sin sonido, en la carpeta `MWAT` de tus videos. Una grabación dura como máximo 15 minutos.

## 13. Control por IA (MCP)

MWAT es un servidor [MCP](https://modelcontextprotocol.io) por entrada y salida estándar. El comando es `mwat.exe mcp`. Si la app está cerrada, se abre con la primera llamada.

### Conectar

*Claude*, en las tarjetas.

| Programa | Cómo |
|---|---|
| Claude Code | *Conectar*. A mano: `claude mcp add --scope user mwat -- "ruta\mwat.exe" mcp` |
| Claude Code en WSL | *Conectar*, en la entrada con el nombre de tu Linux. Tiene que estar en marcha |
| Claude Desktop | *Crear extensión* deja `MWAT.mcpb` en Descargas. Arrástralo a la ventana de Claude y pulsa *Instalar* |
| Otros | *Copiar configuración* |

Mientras la IA trabaja, la etiqueta dice qué hace. *Detener* rechaza todas sus acciones hasta que pulses *Reanudar*.

### Convenciones

- **`phone`**: casi todas las herramientas lo aceptan. Es el nombre del teléfono y, si falta, se usa el principal.
- **Objetivo**: texto visible (`Entrar`), una referencia de `read` (`e45`), `css=<selector>` o `x,y` de una captura. Con nombres repetidos, `inside` dice dónde buscar.
- **`screenshot: true`**: en las acciones que lo admiten, añade una captura del resultado.
- Las acciones esperan a que se vayan las pantallas de carga y a que la página se calme. Después cuentan qué cambió: dirección, llamadas a APIs, mensajes, errores y preguntas, o que no pasó nada.

### Teléfonos y condiciones

| Herramienta | Qué hace | Parámetros propios |
|---|---|---|
| `phones` | Lista los teléfonos, su estado y su página | |
| `open_phone` | Abre uno cerrado | `url` |
| `clone_phone` | Clona | `name`, `session`, `tone`, `url` |
| `arrange_phones` | Ordena los teléfonos abiertos | `layout` (`align`, `fit`, `minimize`, `restore`), `window_zoom`, `group`, `share` |
| `close_phone` | Cierra y conserva la sesión | |
| `delete_phone` | Borra un clon y su sesión | `phone` |
| `configure` | Cambia modelo, orientación, red, tema, ventana o nombre | `device`, `width`, `height`, `pixel_ratio`, `landscape`, `full_screen`, `theme`, `network` (`online`, `4g`, `slow3g`, `offline`), `window_zoom`, `on_top`, `cards`, `watch`, `name`, `tone` |
| `permissions` | Consulta o cambia los permisos y el GPS | `location`, `notifications`, `camera`, `microphone`, `clipboard` (`ask`, `allow`, `block`), `gps`, `reload` |

### Usar la página

| Herramienta | Qué hace | Parámetros propios |
|---|---|---|
| `navigate` | Abre una dirección o se mueve por el historial | `url`, `action` (`back`, `forward`, `reload`, `hard_reload`) |
| `tap` | Toca, con doble toque o pulsación larga | `target`, `inside`, `double`, `hold_ms` |
| `type` | Escribe, elige en listas y pone fechas, horas y colores | `text`, `into`, `inside`, `append`, `submit` |
| `press` | Pulsa una tecla o combinación | `key`, `times` |
| `scroll` | Se desplaza o lleva un elemento a la vista | `to`, `direction`, `amount`, `inside` |
| `drag` | Arrastra de un lugar a otro | `from`, `to`, `hold_ms`, `duration_ms` |
| `pinch` | Zoom con dos dedos | `scale`, `at` |
| `wait` | Espera un texto, que desaparezca, una dirección o un tiempo | `text`, `gone`, `url`, `seconds`, `timeout` |
| `dialog` | Responde a un aviso o a un permiso | `accept`, `text`, `remember` |
| `upload` | Entrega archivos a un campo | `target`, `files` |

### Ver y revisar

| Herramienta | Qué hace | Parámetros propios |
|---|---|---|
| `read` | La página como texto, con referencias | `find`, `limit` |
| `screenshot` | Captura de la página, una zona o el teléfono entero | `target`, `area`, `full_page`, `frame`, `save`, `overwrite` |
| `console` | Mensajes y errores | `errors`, `find`, `limit` |
| `network` | Peticiones, o una en detalle | `request`, `find`, `kind`, `failed`, `limit`, `full` |
| `storage` | Cookies y datos guardados | `find`, `full` |
| `clear_site_data` | Borra todo lo que guardó el sitio y recarga | |
| `performance` | LCP, FCP, saltos de contenido, bloqueos, peso y APIs | `reload` |
| `check` | Problemas típicos en móvil: desborde lateral, botones pequeños, texto diminuto, imágenes rotas | |
| `evaluate` | Ejecuta JavaScript en la página | `code` |
| `cdp` | Llama a cualquier método del Chrome DevTools Protocol | `method`, `params` |

### Grabar

| Herramienta | Qué hace | Parámetros propios |
|---|---|---|
| `record_start` | Empieza a grabar hasta tres teléfonos | `phones`, `chapter`, `hide` |
| `chapter` | Divide en capítulos, repite uno, pausa o descarta la toma | `name`, `phones`, `pause`, `discard` |
| `caption` | Escribe un rótulo junto al teléfono | `text`, `seconds` |
| `camera` | Acerca la cámara a un elemento, una zona o un teléfono | `target`, `area` |
| `record_stop` | Termina y monta el video. Se puede repetir con otras opciones | `save`, `overwrite`, `format`, `zoom`, `quality`, `chapters`, `background`, `gif`, `real_time`, `discard` |
| `video_frame` | Muestra un instante del último video | `second`, `save`, `overwrite` |

### Varias a la vez

`batch` ejecuta una lista de `steps`, cada uno con `tool` y `args`, y se detiene en el primero que falle.

La descripción completa de cada parámetro está en [`tools.json`](../src-tauri/src/agent/tools.json), que es exactamente lo que recibe la IA.

## 14. Archivos y variables

| Ruta | Contenido |
|---|---|
| `%LOCALAPPDATA%\dev.mwat.app\phones.json` | Teléfonos, ajustes y direcciones recientes |
| `%LOCALAPPDATA%\dev.mwat.app\cookies` | Cookies sin caducidad de cada teléfono, cifradas con tu cuenta de Windows |
| `%LOCALAPPDATA%\dev.mwat.app` | También los perfiles del navegador, con el resto de cada sesión |
| Carpeta `MWAT` de tus videos | Videos y GIF |

| Variable | Efecto |
|---|---|
| `MWAT_HOME` | Usa otra carpeta de datos, para probar sin tocar la tuya |
| `MWAT_SOLID` | Apaga el cristal |

Las capturas, los videos, las cookies y los comandos cURL pueden contener datos privados. Revísalos antes de compartirlos.
