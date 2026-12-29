//! Somente tentativas criadas nesta sessão são elegíveis para descarte.
//! Os caminhos vêm da criação, nunca do JSON retornado pela interface.
use crate::{paths::AppPaths, project::ProjectInfo};
use anyhow::{ensure, Result};
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Clone)]
pub struct Draft {
    id: String,
    bundle: PathBuf,
    target: PathBuf,
    cover: Option<PathBuf>,
    linked: bool,
}

fn ordinary(path: &Path) -> Result<bool> {
    let meta = fs::symlink_metadata(path)?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return Ok(false);
        }
    }
    Ok(!meta.file_type().is_symlink())
}

fn retry(mut action: impl FnMut() -> std::io::Result<()>) -> Result<()> {
    for delay in [0, 25, 75, 150] {
        if delay > 0 {
            std::thread::sleep(std::time::Duration::from_millis(delay))
        }
        match action() {
            Ok(()) => return Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) if delay == 150 => return Err(e.into()),
            Err(_) => {}
        }
    }
    unreachable!()
}

impl Draft {
    pub fn capture(paths: &AppPaths, info: &ProjectInfo) -> Result<Self> {
        let bundle = PathBuf::from(&info.bundle_path);
        ensure!(
            bundle.parent() == Some(paths.projects_dir.as_path())
                && bundle.extension().is_some_and(|e| e == "audionproj"),
            "Pasta de trabalho inválida"
        );
        let target = bundle.canonicalize()?;
        let cover = info.image_path.as_ref().map(PathBuf::from);
        if let Some(ref file) = cover {
            ensure!(
                file.parent() == Some(bundle.join("intake").as_path())
                    && file.file_stem().is_some_and(|s| s == "frame"),
                "Cópia de capa inválida"
            );
        }
        Ok(Self {
            id: info.project_id.clone(),
            linked: !ordinary(&bundle)?,
            bundle,
            target,
            cover,
        })
    }

    pub fn discard(&self, paths: &AppPaths, bundle: &Path, id: &str) -> Result<()> {
        ensure!(
            self.id == id && bundle == self.bundle && bundle.canonicalize()? == self.target,
            "O destino do projeto mudou."
        );
        let root = &self.target;
        ensure!(
            ordinary(root)? && self.linked != ordinary(bundle)?,
            "O vínculo da pasta mudou."
        );
        let dirs = ["intake", "diagnostics", "edl.history", ".runtime"];
        for d in dirs {
            let p = root.join(d);
            ensure!(
                ordinary(&p)? && p.is_dir(),
                "Subpasta redirecionada ou indisponível"
            );
        }
        let manifest = root.join("manifest.json");
        let marker = root.join(".runtime/director.cancelled");
        ensure!(
            ordinary(&manifest)? && ordinary(&marker)? && fs::read_to_string(&marker)? == id,
            "Tentativa sem confirmação de cancelamento"
        );
        let info: ProjectInfo = serde_json::from_slice(&fs::read(&manifest)?)?;
        ensure!(
            info.project_id == id && info.bundle_path == self.bundle.to_string_lossy(),
            "O projeto mudou."
        );
        for file in [
            "edl.json",
            "report.json",
            "report.md",
            ".runtime/director.saving",
            ".runtime/director.pending",
        ] {
            ensure!(
                !root.join(file).try_exists()?,
                "Projeto em gravação ou concluído"
            );
        }
        // Se houver material desconhecido, não desmontar um possível projeto do usuário.
        let files = [
            "chat_transcript.jsonl",
            "designer-plan.json",
            "ai_brief.json",
            "variation.json",
            "rejected-clips.json",
            "designer-plan.json.tmp",
            "ai_brief.json.tmp",
            "manifest.json.tmp",
        ];
        let cover = self.cover.as_ref().and_then(|p| p.file_name());
        for dir in ["", "intake", "diagnostics", "edl.history", ".runtime"] {
            for entry in fs::read_dir(root.join(dir))? {
                let entry = entry?;
                let name = entry.file_name();
                let key = name.to_string_lossy();
                let known = match dir {
                    "" => {
                        dirs.contains(&key.as_ref())
                            || files.contains(&key.as_ref())
                            // Temporário de `atomic_write`: "<arquivo>.<processo>.tmp".
                            || key.strip_suffix(".tmp").and_then(|name| name.rsplit_once('.'))
                                .is_some_and(|(name, pid)| files.contains(&name) && pid.parse::<u32>().is_ok())
                            || key == "manifest.json"
                    }
                    "intake" => Some(name.as_os_str()) == cover,
                    ".runtime" => matches!(key.as_ref(), "director.lock" | "director.cancelled"),
                    _ => false,
                };
                ensure!(
                    known && ordinary(&entry.path())?,
                    "Material adicional encontrado. Pasta preservada."
                );
            }
        }
        if let Ok(raw) = fs::read(&paths.active_file) {
            if let Ok(active) = serde_json::from_slice::<serde_json::Value>(&raw) {
                if active["bundle_path"].as_str() == Some(&info.bundle_path) {
                    fs::remove_file(&paths.active_file)?;
                }
            }
        }
        for name in files {
            retry(|| fs::remove_file(root.join(name)))?;
        }
        if let Some(name) = cover {
            retry(|| fs::remove_file(root.join("intake").join(name)))?;
        }
        retry(|| fs::remove_file(root.join(".runtime/director.lock")))?;
        retry(|| fs::remove_file(&manifest))?;
        retry(|| fs::remove_file(&marker))?;
        for d in dirs {
            retry(|| fs::remove_dir(root.join(d)))?;
        }
        if self.linked {
            ensure!(
                bundle.canonicalize()? == self.target,
                "O vínculo da pasta mudou."
            );
            #[cfg(windows)]
            retry(|| fs::remove_dir(bundle))?;
            #[cfg(not(windows))]
            retry(|| fs::remove_file(bundle))?;
        }
        retry(|| fs::remove_dir(root))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{composition, project};
    fn setup() -> (AppPaths, ProjectInfo, Draft) {
        let paths = AppPaths::resolve(Some(
            std::env::temp_dir().join(uuid::Uuid::new_v4().to_string()),
        ))
        .unwrap();
        let info =
            project::create_project(&paths, "Chuva", None, None, None, None, 36000, None).unwrap();
        let bundle = Path::new(&info.bundle_path);
        let draft = Draft::capture(&paths, &info).unwrap();
        composition::prepare(bundle, &info.project_id).unwrap();
        composition::cancel(bundle, &info.project_id).unwrap();
        (paths, info, draft)
    }
    #[test]
    fn removes_only_cancelled_draft_and_keeps_other_active_pointer() {
        let (paths, info, draft) = setup();
        let bundle = Path::new(&info.bundle_path);
        fs::write(bundle.join("variation.json"), b"{}").unwrap();
        let other =
            project::create_project(&paths, "Outro", None, None, None, None, 36000, None).unwrap();
        assert!(draft.discard(&paths, bundle, "wrong").is_err());
        draft.discard(&paths, bundle, &info.project_id).unwrap();
        assert!(!bundle.exists());
        assert_eq!(
            project::get_active_bundle(&paths),
            Some(PathBuf::from(other.bundle_path))
        );
        fs::remove_dir_all(paths.data_dir).unwrap();
    }
    #[test]
    fn protects_audio_and_foreign_material() {
        let (paths, info, draft) = setup();
        let bundle = Path::new(&info.bundle_path);
        for name in ["edl.json", "intake/original.wav", "diagnostics/manual.txt"] {
            let path = bundle.join(name);
            fs::write(&path, b"preservar").unwrap();
            assert!(draft.discard(&paths, bundle, &info.project_id).is_err());
            assert_eq!(fs::read(&path).unwrap(), b"preservar");
            fs::remove_file(path).unwrap();
        }
        draft.discard(&paths, bundle, &info.project_id).unwrap();
        assert!(!paths.active_file.exists());
        fs::remove_dir_all(paths.data_dir).unwrap();
    }
}
