# MovilView

App de Windows para probar webs en vista móvil: muestra el sitio dentro del marco de un teléfono y abre un inspector en una ventana aparte. Hecha en Rust con Tauri 2 y WebView2.

## Uso

Escribe una dirección. Para un proyecto local basta el puerto: `3000` abre `http://localhost:3000`.

- **Dispositivo**: iPhone, Galaxy, Pixel, Redmi, iPad mini o una medida propia. Al cambiarlo, la página se recarga.
- **Vista**: *Navegador* descuenta las barras del sistema y del navegador. *Pantalla completa* equivale a una app web instalada, con `env(safe-area-inset-*)`.
- **Red**: 4G, 3G lento o sin conexión.
- **Recarga automática**: elige una carpeta y la página se recarga al guardar. No hace falta si tu proyecto ya tiene hot reload.
- **Capturar**: guarda un PNG con el marco, a la densidad del dispositivo.
- **Inspector**: APIs (cabeceras, payload, respuesta y cURL), consola y storage. *Elementos y más* abre las DevTools completas de Chromium.

## Límites

- El motor es Chromium. Simula pantalla, táctil y user agent, **pero no reproduce fallos propios de Safari/iOS**: para eso hace falta un dispositivo real.
- La altura de las barras del navegador es aproximada; en un teléfono cambia con la versión y al desplazarse.
- Los enlaces que abren pestañas o ventanas se cargan en la misma pantalla. Los inicios de sesión que dependen de una ventana emergente pueden fallar.
- El panel de APIs no muestra lo que ocurre dentro de iframes de otros dominios ni de service workers. Las DevTools sí.
- Las cookies y capturas pueden contener datos privados, y *Copiar cURL* incluye las credenciales de la petición.

## Desarrollo

Requiere Rust (MSVC) y Node, que solo se usa para la CLI de Tauri y el sitio de prueba.

```powershell
cd src-tauri; cargo run          # abrir la app
cd src-tauri; cargo test         # pruebas
node test-site/server.mjs        # sitio de prueba en http://localhost:4599
npx @tauri-apps/cli build        # instalador en src-tauri/target/release/bundle/nsis
```

Para añadir un teléfono, agrega una línea en `src-tauri/src/devices.rs`.

El sitio se carga en un webview sin permisos sobre la app (`src-tauri/capabilities/ui.json`). Cada comando nuevo debe declararse también en `src-tauri/build.rs`.
