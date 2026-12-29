//! Convierte lo que se escribe en la barra de direcciones en una URL.
use url::{Host, Url};

pub fn normalize(input: &str) -> Result<Url, String> {
    let text = input.trim();
    if text.is_empty() {
        return Err("Escribe una dirección".into());
    }
    let candidate = if text.contains("://") {
        text.to_string()
    } else {
        // "3000" y ":3000" son puertos locales.
        let port = text.strip_prefix(':').unwrap_or(text);
        let digits = port.split('/').next().unwrap_or("");
        if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
            format!("http://localhost:{port}")
        } else if is_local(text) {
            format!("http://{text}")
        } else {
            format!("https://{text}")
        }
    };
    let url = Url::parse(&candidate).map_err(|_| format!("Dirección no válida: {text}"))?;
    match url.scheme() {
        "http" | "https" => {}
        other => return Err(format!("Solo se admite http o https, no {other}")),
    }
    let host = url.host_str().unwrap_or("");
    if !text.contains("://") && !host.contains('.') && !is_local(host) && !host.starts_with('[') {
        return Err(format!("Dirección no válida: {text}"));
    }
    Ok(url)
}

/// Dirección de este equipo o de la red local. Ahí es normal un certificado hecho en casa.
pub fn is_private(url: &Url) -> bool {
    match url.host() {
        Some(Host::Domain(name)) => name == "localhost" || [".localhost", ".local", ".test"].iter().any(|end| name.ends_with(end)),
        Some(Host::Ipv4(ip)) => ip.is_loopback() || ip.is_private() || ip.is_link_local(),
        Some(Host::Ipv6(ip)) => ip.is_loopback(),
        None => false,
    }
}

fn is_local(text: &str) -> bool {
    let host = text.split(['/', '?', '#']).next().unwrap_or("");
    let host = host.rsplit_once(':').map_or(host, |(h, _)| h);
    host == "localhost"
        || host.ends_with(".localhost")
        || host.ends_with(".local")
        || host.parse::<std::net::Ipv4Addr>().is_ok()
}

#[cfg(test)]
mod tests {
    use super::{is_private, normalize};

    #[test]
    fn certificados_propios_solo_en_la_red_local() {
        for (url, expected) in [
            ("https://localhost:3000/", true),
            ("https://192.168.1.10/", true),
            ("https://[::1]:8443/", true),
            ("https://mi-app.test/", true),
            ("https://8.8.8.8/", false),
            ("https://ejemplo.com/", false),
            ("https://localhost.ejemplo.com/", false),
        ] {
            assert_eq!(is_private(&url.parse().unwrap()), expected, "{url}");
        }
    }

    #[test]
    fn direcciones() {
        for (input, expected) in [
            ("3000", "http://localhost:3000/"),
            (":5173/login", "http://localhost:5173/login"),
            ("localhost:3000", "http://localhost:3000/"),
            ("localhost", "http://localhost/"),
            ("192.168.1.10:8080/a", "http://192.168.1.10:8080/a"),
            ("ejemplo.com/ruta?x=1", "https://ejemplo.com/ruta?x=1"),
            ("  http://ejemplo.com ", "http://ejemplo.com/"),
        ] {
            assert_eq!(normalize(input).unwrap().as_str(), expected, "{input}");
        }
        for bad in ["", "hola", "hola mundo", "ftp://x.com", "99999999", "javascript://x"] {
            assert!(normalize(bad).is_err(), "{bad} debería fallar");
        }
    }
}
