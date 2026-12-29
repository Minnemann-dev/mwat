//! Lo que se recuerda al cerrar: teléfonos, preferencias y perfiles pendientes de borrar.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{fs, io::Write, path::PathBuf};

/// El teléfono principal usa el perfil predeterminado del navegador y no se puede borrar.
pub const MAIN: &str = "main";

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Record {
    /// `main` o, en los clones, el UUID de su perfil de navegador.
    pub id: String,
    pub name: String,
    pub tone: String,
    pub address: String,
    pub on_top: bool,
    /// Centro del teléfono en la pantalla, en píxeles físicos.
    pub center: Option<(i32, i32)>,
    /// Dispositivo, orientación y tamaño: solo los interpreta la interfaz.
    pub view: Value,
}

#[derive(Serialize, Deserialize, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Data {
    pub phones: Vec<Record>,
    /// Tema, transparencia y direcciones recientes: solo los interpreta la interfaz.
    pub prefs: Value,
    /// Perfiles borrados cuyos archivos el navegador aún retenía.
    pub trash: Vec<String>,
}

pub struct Store {
    path: PathBuf,
    dirty: bool,
    pub data: Data,
}

/// Identificador de perfil de WebView2; `None` es el predeterminado.
pub fn profile(id: &str) -> Result<Option<[u8; 16]>, String> {
    if id == MAIN {
        return Ok(None);
    }
    uuid::Uuid::parse_str(id)
        .map(|u| Some(*u.as_bytes()))
        .map_err(|_| format!("Identificador no válido: {id}"))
}

impl Store {
    pub fn load(path: PathBuf) -> Self {
        let mut data = match fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|e| {
                // Se aparta en vez de pisarlo: dentro están los perfiles de los clones.
                eprintln!("{} está dañado: {e}", path.display());
                let _ = fs::rename(&path, path.with_extension("damaged.json"));
                Data::default()
            }),
            Err(_) => Data::default(),
        };
        if !data.phones.iter().any(|p| p.id == MAIN) {
            let main = Record { id: MAIN.into(), name: "Principal".into(), tone: "neutral".into(), ..Default::default() };
            data.phones.insert(0, main);
        }
        Self { path, dirty: false, data }
    }

    pub fn find(&self, id: &str) -> Option<&Record> {
        self.data.phones.iter().find(|p| p.id == id)
    }

    /// Cambia los datos en memoria; `flush` los escribe después, fuera del hilo principal.
    pub fn edit<T>(&mut self, change: impl FnOnce(&mut Data) -> T) -> T {
        self.dirty = true;
        change(&mut self.data)
    }

    pub fn edit_phone(&mut self, id: &str, change: impl FnOnce(&mut Record)) {
        self.edit(|d| d.phones.iter_mut().find(|p| p.id == id).map(change));
    }

    /// Contenido por escribir, si hay cambios.
    pub fn pending(&mut self) -> Option<(PathBuf, Vec<u8>)> {
        std::mem::take(&mut self.dirty)
            .then(|| (self.path.clone(), serde_json::to_vec_pretty(&self.data).unwrap_or_default()))
    }
}

/// Escribe en un archivo temporal y lo renombra: un corte de luz no deja el original a medias.
pub fn write(path: PathBuf, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let temp = path.with_extension("tmp");
    let mut file = fs::File::create(&temp)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    fs::rename(temp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("movilview-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn guarda_y_recupera() {
        let dir = folder("store");
        let path = dir.join("phones.json");
        let mut store = Store::load(path.clone());
        assert_eq!(store.data.phones.len(), 1, "siempre hay un principal");
        assert!(store.pending().is_none(), "sin cambios no se escribe");
        store.edit(|d| {
            d.trash.push("x".into());
            d.phones.push(Record { id: "a".into(), name: "Admin".into(), center: Some((-5, 9)), ..Default::default() });
        });
        store.edit_phone("a", |p| p.tone = "blue".into());
        let (to, bytes) = store.pending().unwrap();
        write(to, &bytes).unwrap();
        let again = Store::load(path);
        assert_eq!(again.data, store.data);
        assert_eq!(again.find("a").unwrap().tone, "blue");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn un_archivo_roto_se_aparta() {
        let dir = folder("roto");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("phones.json");
        fs::write(&path, "{\"phones\": [").unwrap();
        let store = Store::load(path.clone());
        assert_eq!(store.data.phones[0].id, MAIN);
        assert!(dir.join("phones.damaged.json").exists() && !path.exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn perfiles() {
        assert_eq!(profile(MAIN), Ok(None));
        assert!(profile("0f8fad5bd9cb469fa16570867728950e").unwrap().is_some());
        assert!(profile("../fuera").is_err());
    }
}
