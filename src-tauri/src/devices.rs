//! Catálogo de dispositivos. Medidas en píxeles CSS, en vertical.
use serde::Serialize;

#[derive(Clone, Copy, Serialize, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Os {
    Ios,
    Ipados,
    Android,
}

/// Recorte de la pantalla: isla dinámica, cámara perforada o ninguno.
#[derive(Clone, Copy, Serialize, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Cutout {
    None,
    Island,
    Hole,
}

#[derive(Clone, Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Device {
    pub id: &'static str,
    pub name: &'static str,
    pub width: u32,
    pub height: u32,
    pub dpr: f64,
    pub os: Os,
    pub cutout: Cutout,
    /// Radio de las esquinas de la pantalla.
    pub radius: u32,
    /// Alto de la barra de estado.
    pub status: u32,
    pub model: &'static str,
    /// Color del marco.
    pub body: &'static str,
}

macro_rules! device {
    ($id:literal, $name:literal, $w:literal x $h:literal @ $dpr:literal, $os:ident, $cut:ident, r $r:literal, s $s:literal, $model:literal, $body:literal) => {
        Device {
            id: $id, name: $name, width: $w, height: $h, dpr: $dpr, os: Os::$os,
            cutout: Cutout::$cut, radius: $r, status: $s, model: $model, body: $body,
        }
    };
}

#[rustfmt::skip]
pub const DEVICES: &[Device] = &[
    device!("iphone-16-pro-max", "iPhone 16 Pro Max", 440 x 956 @ 3.0, Ios, Island, r 62, s 62, "iPhone", "#8f8a81"),
    device!("iphone-16-pro", "iPhone 16 Pro", 402 x 874 @ 3.0, Ios, Island, r 62, s 62, "iPhone", "#a89a88"),
    device!("iphone-15", "iPhone 15", 393 x 852 @ 3.0, Ios, Island, r 55, s 59, "iPhone", "#5b6470"),
    device!("iphone-se", "iPhone SE", 375 x 667 @ 2.0, Ios, None, r 0, s 20, "iPhone", "#2c2d31"),
    device!("galaxy-s24-ultra", "Galaxy S24 Ultra", 384 x 832 @ 3.75, Android, Hole, r 10, s 36, "SM-S928B", "#77736c"),
    device!("galaxy-s24", "Galaxy S24", 360 x 780 @ 3.0, Android, Hole, r 36, s 36, "SM-S921B", "#4a4c57"),
    device!("galaxy-a54", "Galaxy A54", 412 x 892 @ 2.625, Android, Hole, r 34, s 36, "SM-A546B", "#3b3d42"),
    device!("pixel-9-pro", "Pixel 9 Pro", 427 x 952 @ 3.0, Android, Hole, r 48, s 40, "Pixel 9 Pro", "#9a9e98"),
    device!("pixel-8", "Pixel 8", 412 x 915 @ 2.625, Android, Hole, r 42, s 40, "Pixel 8", "#5d615c"),
    device!("redmi-note-13", "Redmi Note 13", 393 x 873 @ 2.75, Android, Hole, r 30, s 36, "23129RAA4G", "#34414a"),
    device!("ipad-mini", "iPad mini", 744 x 1133 @ 2.0, Ipados, None, r 22, s 24, "iPad", "#7d7f8c"),
];

pub fn user_agent(os: Os, chrome_major: &str) -> String {
    match os {
        Os::Ios => "Mozilla/5.0 (iPhone; CPU iPhone OS 18_6 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.6 Mobile/15E148 Safari/604.1".into(),
        // Safari en iPad se identifica como Mac de forma predeterminada.
        Os::Ipados => "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.6 Safari/605.1.15".into(),
        Os::Android => format!("Mozilla/5.0 (Linux; Android 10; K) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/{chrome_major}.0.0.0 Mobile Safari/537.36"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn catalogo_valido() {
        let ids: HashSet<_> = DEVICES.iter().map(|d| d.id).collect();
        assert_eq!(ids.len(), DEVICES.len(), "ids repetidos");
        for d in DEVICES {
            assert!(d.height > d.width, "{} no está en vertical", d.id);
            assert!((1.0..=4.0).contains(&d.dpr));
            assert!(d.radius * 2 < d.width);
        }
    }

    #[test]
    fn user_agents() {
        assert!(user_agent(Os::Ios, "1").contains("iPhone"));
        assert!(user_agent(Os::Android, "159").contains("Chrome/159.0.0.0 Mobile"));
    }
}
