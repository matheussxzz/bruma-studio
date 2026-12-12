//! Acervo local e pacotes de atualização (v5.1).
//!
//! - **Copiar para este PC**: copia o acervo (ex.: do Google Drive) para uma pasta local, mantendo a
//!   estrutura de pastas. Arquivos já copiados (mesmo tamanho) são pulados, então dá para retomar.
//! - **Pacote `.audionpack`**: um zip (sem recompressão) com as gravações e um `manifest.json` com a
//!   impressão digital de cada uma. Exportar: gravações indexadas a partir de uma data. Importar:
//!   extrai na pasta do acervo local, sem sobrescrever nada que já exista.
//!
//! O catálogo identifica cada gravação pelo conteúdo, então mudar o acervo de lugar mantém o
//! histórico de originalidade e os projetos.

use crate::{decode, security};
use anyhow::{anyhow, bail, Result};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use walkdir::WalkDir;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct LibraryProgress {
    pub stage: String,
    pub done_files: usize,
    pub total_files: usize,
    pub done_bytes: u64,
    pub total_bytes: u64,
    pub current: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct LibraryResult {
    pub copied: usize,
    pub skipped: usize,
    pub bytes: u64,
    pub dest: String,
    pub message: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct PackEntry {
    pub rel_path: String,
    pub size: u64,
    pub clip_id: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct PackManifest {
    pub format: String,
    pub created_at: String,
    pub since: Option<String>,
    pub files: Vec<PackEntry>,
}

const PACK_FORMAT: &str = "audionpack/1";

fn audio_files(root: &Path) -> Vec<(PathBuf, String, u64)> {
    let mut out = Vec::new();
    for e in WalkDir::new(root).follow_links(false).into_iter().flatten() {
        if !e.file_type().is_file() || !decode::is_supported_audio(e.path()) {
            continue;
        }
        let Ok(rel) = e.path().strip_prefix(root) else { continue };
        let rel = rel.to_string_lossy().into_owned();
        if security::check_relative(&rel).is_err() {
            continue;
        }
        let size = e.metadata().map(|m| m.len()).unwrap_or(0);
        out.push((e.path().to_path_buf(), rel, size));
    }
    out
}

/// Copia todas as gravações das pastas de origem para `dest`, mantendo as subpastas.
pub fn copy_library<F: Fn(LibraryProgress)>(
    sources: &[String],
    dest: &Path,
    cancel: &AtomicBool,
    on_progress: F,
) -> Result<LibraryResult> {
    std::fs::create_dir_all(dest)?;
    let dest_c = std::fs::canonicalize(dest).unwrap_or_else(|_| dest.to_path_buf());
    let mut files = Vec::new();
    for src in sources {
        let sp = Path::new(src);
        if !sp.exists() {
            continue;
        }
        let sc = std::fs::canonicalize(sp).unwrap_or_else(|_| sp.to_path_buf());
        if dest_c.starts_with(&sc) || sc.starts_with(&dest_c) {
            bail!("a pasta de destino não pode ficar dentro do acervo de origem (nem o contrário)");
        }
        files.extend(audio_files(&sc));
    }
    if files.is_empty() {
        bail!("nenhuma gravação encontrada nas pastas do acervo");
    }
    let total_bytes: u64 = files.iter().map(|f| f.2).sum();
    if let Ok(free) = fs2::available_space(&dest_c) {
        let missing: u64 = files
            .iter()
            .filter(|(_, rel, size)| std::fs::metadata(dest_c.join(rel)).map(|m| m.len() != *size).unwrap_or(true))
            .map(|f| f.2)
            .sum();
        if missing > free {
            bail!(
                "espaço insuficiente: faltam copiar {:.1} GB e há {:.1} GB livres",
                missing as f64 / 1e9,
                free as f64 / 1e9
            );
        }
    }
    let (mut copied, mut skipped, mut done_bytes) = (0usize, 0usize, 0u64);
    let total = files.len();
    for (i, (src, rel, size)) in files.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            bail!("cópia cancelada ({} de {} arquivos copiados; dá para retomar depois)", copied, total);
        }
        let target = dest_c.join(rel);
        let same = std::fs::metadata(&target).map(|m| m.len() == *size).unwrap_or(false);
        if same {
            skipped += 1;
        } else {
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent)?;
            }
            // Copia para .part e renomeia: arquivo pela metade nunca vira gravação "pronta".
            let tmp = target.with_extension("audionpart");
            std::fs::copy(src, &tmp).map_err(|e| anyhow!("{}: {}", rel, e))?;
            std::fs::rename(&tmp, &target)?;
            copied += 1;
        }
        done_bytes += size;
        if i % 3 == 0 || i + 1 == total {
            on_progress(LibraryProgress {
                stage: "copying".into(),
                done_files: i + 1,
                total_files: total,
                done_bytes,
                total_bytes,
                current: rel.clone(),
            });
        }
    }
    Ok(LibraryResult {
        copied,
        skipped,
        bytes: total_bytes,
        dest: dest_c.to_string_lossy().into_owned(),
        message: format!(
            "{} gravações copiadas, {} já estavam lá ({:.1} GB no total).",
            copied,
            skipped,
            total_bytes as f64 / 1e9
        ),
    })
}

/// Cria um pacote com as gravações indexadas a partir de `since` (AAAA-MM-DD), ou todas.
pub fn export_pack<F: Fn(LibraryProgress)>(
    db_path: &Path,
    roots: &[String],
    since: Option<&str>,
    out_file: &Path,
    on_progress: F,
) -> Result<LibraryResult> {
    let conn = Connection::open(db_path)?;
    let mut stmt = conn.prepare(
        "SELECT clip_id, root_folder, rel_path, file_size, indexed_at FROM vfx_files ORDER BY rel_path",
    )?;
    let rows: Vec<(String, String, String, i64, String)> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get::<_, Option<String>>(4)?.unwrap_or_default())))?
        .flatten()
        .filter(|r| since.map(|d| r.4.as_str() >= d).unwrap_or(true))
        .collect();
    if rows.is_empty() {
        bail!("nenhuma gravação nova nesse período");
    }
    if let Some(parent) = out_file.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = out_file.with_extension("audionpack.part");
    let f = std::fs::File::create(&tmp)?;
    let mut zip = zip::ZipWriter::new(f);
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Stored)
        .large_file(true);
    let total_bytes: u64 = rows.iter().map(|r| r.3.max(0) as u64).sum();
    let mut manifest = PackManifest {
        format: PACK_FORMAT.into(),
        created_at: crate::util::now_iso(),
        since: since.map(str::to_string),
        files: Vec::new(),
    };
    let mut done_bytes = 0u64;
    let total = rows.len();
    let mut buf = vec![0u8; 1 << 20];
    for (i, (clip_id, root, rel, size, _)) in rows.iter().enumerate() {
        let full = match security::resolve_vault_file(root, rel, roots) {
            Ok(p) if p.exists() => p,
            _ => continue,
        };
        let name = format!("acervo/{}", rel.replace('\\', "/"));
        zip.start_file(name, opts)?;
        let mut src = std::fs::File::open(&full)?;
        loop {
            let n = src.read(&mut buf)?;
            if n == 0 {
                break;
            }
            zip.write_all(&buf[..n])?;
        }
        manifest.files.push(PackEntry { rel_path: rel.replace('\\', "/"), size: *size as u64, clip_id: Some(clip_id.clone()) });
        done_bytes += (*size).max(0) as u64;
        on_progress(LibraryProgress {
            stage: "packing".into(),
            done_files: i + 1,
            total_files: total,
            done_bytes,
            total_bytes,
            current: rel.clone(),
        });
    }
    zip.start_file("manifest.json", opts)?;
    zip.write_all(&serde_json::to_vec_pretty(&manifest)?)?;
    zip.finish()?;
    std::fs::rename(&tmp, out_file)?;
    Ok(LibraryResult {
        copied: manifest.files.len(),
        skipped: 0,
        bytes: done_bytes,
        dest: out_file.to_string_lossy().into_owned(),
        message: format!("Pacote com {} gravações ({:.2} GB).", manifest.files.len(), done_bytes as f64 / 1e9),
    })
}

/// Importa um `.audionpack` para a pasta do acervo local (nunca sobrescreve).
pub fn import_pack<F: Fn(LibraryProgress)>(pack: &Path, dest_root: &Path, on_progress: F) -> Result<LibraryResult> {
    let f = std::fs::File::open(pack)?;
    let mut zip = zip::ZipArchive::new(f).map_err(|e| anyhow!("pacote inválido: {}", e))?;
    let manifest: PackManifest = {
        let mut m = zip.by_name("manifest.json").map_err(|_| anyhow!("pacote sem manifest.json"))?;
        let mut s = String::new();
        m.read_to_string(&mut s)?;
        serde_json::from_str(&s)?
    };
    if manifest.format != PACK_FORMAT {
        bail!("formato de pacote desconhecido: {}", manifest.format);
    }
    std::fs::create_dir_all(dest_root)?;
    let total_bytes: u64 = manifest.files.iter().map(|f| f.size).sum();
    let total = manifest.files.len();
    let (mut copied, mut skipped, mut done_bytes) = (0usize, 0usize, 0u64);
    for (i, entry) in manifest.files.iter().enumerate() {
        security::check_relative(&entry.rel_path).map_err(|_| anyhow!("caminho bloqueado no pacote: {}", entry.rel_path))?;
        let target = dest_root.join(entry.rel_path.replace('/', std::path::MAIN_SEPARATOR_STR));
        if !target.starts_with(dest_root) {
            bail!("caminho bloqueado no pacote: {}", entry.rel_path);
        }
        if target.exists() {
            skipped += 1;
        } else {
            let mut zf = zip
                .by_name(&format!("acervo/{}", entry.rel_path))
                .map_err(|_| anyhow!("arquivo ausente no pacote: {}", entry.rel_path))?;
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let tmp = target.with_extension("audionpart");
            let mut out = std::fs::File::create(&tmp)?;
            std::io::copy(&mut zf, &mut out)?;
            drop(out);
            std::fs::rename(&tmp, &target)?;
            copied += 1;
        }
        done_bytes += entry.size;
        on_progress(LibraryProgress {
            stage: "importing".into(),
            done_files: i + 1,
            total_files: total,
            done_bytes,
            total_bytes,
            current: entry.rel_path.clone(),
        });
    }
    Ok(LibraryResult {
        copied,
        skipped,
        bytes: done_bytes,
        dest: dest_root.to_string_lossy().into_owned(),
        message: format!("{} gravações novas importadas, {} já existiam.", copied, skipped),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav(path: &Path, secs: usize) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let sr = 8000u32;
        let n = sr as usize * secs;
        let mut b = Vec::new();
        b.extend_from_slice(b"RIFF");
        b.extend_from_slice(&((36 + n * 2) as u32).to_le_bytes());
        b.extend_from_slice(b"WAVEfmt ");
        b.extend_from_slice(&16u32.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&sr.to_le_bytes());
        b.extend_from_slice(&(sr * 2).to_le_bytes());
        b.extend_from_slice(&2u16.to_le_bytes());
        b.extend_from_slice(&16u16.to_le_bytes());
        b.extend_from_slice(b"data");
        b.extend_from_slice(&((n * 2) as u32).to_le_bytes());
        for i in 0..n {
            b.extend_from_slice(&(((i as f64 * 0.05).sin() * 8000.0) as i16).to_le_bytes());
        }
        std::fs::write(path, b).unwrap();
    }

    #[test]
    fn copy_resumes_and_pack_roundtrip_keeps_catalog_ids() {
        let base = std::env::temp_dir().join(format!("audion_lib_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let drive = base.join("drive");
        wav(&drive.join("chuva").join("a.wav"), 2);
        wav(&drive.join("vento").join("b.wav"), 2);
        let local = base.join("local");
        let stop = AtomicBool::new(false);

        let r1 = copy_library(&[drive.to_string_lossy().into_owned()], &local, &stop, |_| {}).unwrap();
        assert_eq!((r1.copied, r1.skipped), (2, 0));
        let r2 = copy_library(&[drive.to_string_lossy().into_owned()], &local, &stop, |_| {}).unwrap();
        assert_eq!((r2.copied, r2.skipped), (0, 2), "segunda cópia retoma sem copiar de novo");
        assert!(copy_library(&[drive.to_string_lossy().into_owned()], &drive.join("dentro"), &stop, |_| {}).is_err());

        // Catálogo: indexa no "drive", depois aponta para a cópia local e os ids continuam os mesmos.
        let db = base.join("cat.sqlite");
        crate::catalog::scan_vault(&db, &[drive.to_string_lossy().into_owned()], |_| {}).unwrap();
        let ids_before: Vec<String> = crate::catalog::search_library(&db, "", &[], None, None, 50).unwrap().into_iter().map(|c| c.clip_id).collect();
        let local_root = local.to_string_lossy().into_owned();
        crate::catalog::scan_vault(&db, &[local_root.clone()], |_| {}).unwrap();
        let rec = crate::catalog::get_clip_by_id(&db, &ids_before[0]).unwrap();
        let resolved = security::resolve_vault_file(&rec.root_folder, &rec.rel_path, &[local_root.clone()]).unwrap();
        assert!(resolved.starts_with(std::fs::canonicalize(&local).unwrap()), "endereço atualizado para a cópia local");

        // Pacote: exporta tudo e importa num acervo vazio.
        let pack = base.join("p.audionpack");
        let e = export_pack(&db, &[local_root.clone()], None, &pack, |_| {}).unwrap();
        assert_eq!(e.copied, 2);
        let other = base.join("outro");
        let im = import_pack(&pack, &other, |_| {}).unwrap();
        assert_eq!((im.copied, im.skipped), (2, 0));
        assert!(other.join("chuva").join("a.wav").exists());
        let im2 = import_pack(&pack, &other, |_| {}).unwrap();
        assert_eq!((im2.copied, im2.skipped), (0, 2), "importar de novo não sobrescreve");
        let _ = std::fs::remove_dir_all(&base);
    }
}
