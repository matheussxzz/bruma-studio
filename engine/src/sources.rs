//! Cópia das gravações usadas na mixagem, guardada junto do áudio exportado.
use crate::edl::{Edl, RemixMode, Segment, Track};
use anyhow::{bail, ensure, Result};
use std::collections::HashSet;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

pub const FOLDER: &str = "Áudios usados";

/// Cada gravação que toca, uma vez só, na ordem das camadas: nome do arquivo e onde ele está.
pub fn used(edl: &Edl, db: &Path, roots: &[String]) -> Vec<(String, Result<PathBuf>)> {
    let solo = edl.tracks.iter().any(|t| t.solo == Some(true));
    let mut seen = HashSet::new();
    edl.tracks.iter()
        .filter(|t| t.mute != Some(true) && (!solo || t.solo == Some(true)))
        .flat_map(|t| t.segments.iter().map(move |s| (t, s)))
        .filter(|(_, s)| seen.insert(s.source_clip_id.clone()))
        .map(|(track, s)| locate(edl, db, roots, track, s))
        .collect()
}

/// Nome e lugar da gravação de um trecho.
pub(crate) fn locate(edl: &Edl, db: &Path, roots: &[String], track: &Track, s: &Segment) -> (String, Result<PathBuf>) {
    if s.remix_mode == RemixMode::Direct {
        // O arquivo do projeto tem só um código no nome: o da camada diz o que é.
        let name: String = track.name.chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '_' } else { c }).take(80).collect();
        return (format!("{}.wav", name.trim()), crate::clip_bounce::open_project_audio(db, &edl.project_id, &s.source_clip_id)
            .map(|wave| wave.path));
    }
    match crate::catalog::get_clip_by_id(db, &s.source_clip_id) {
        Ok(rec) => (rec.entry.filename.clone(), crate::security::resolve_vault_file(&rec.root_folder, &rec.rel_path, roots)),
        Err(error) => (s.source_clip_id.clone(), Err(error)),
    }
}

/// Quantidade e bytes das gravações encontradas. Só lê o tamanho: abrir um arquivo do Drive o baixaria.
pub fn size(edl: &Edl, db: &Path, roots: &[String]) -> (usize, u64) {
    used(edl, db, roots).into_iter().filter_map(|(_, path)| Some(std::fs::metadata(path.ok()?).ok()?.len()))
        .fold((0, 0), |(count, bytes), len| (count + 1, bytes + len))
}

/// Copia as gravações para `dir`. Devolve as que não puderam ser copiadas; `Err` só se nada pôde
/// começar ou se a pessoa cancelou. As que já estão completas ficam como estão.
pub fn copy(edl: &Edl, db: &Path, roots: &[String], dir: &Path, cancel: &AtomicBool, on_progress: impl Fn(String)) -> Result<Vec<String>> {
    crate::security::check_output_dir(dir, roots)?;
    let list = used(edl, db, roots);
    std::fs::create_dir_all(dir)?;
    let (_, need) = size(edl, db, roots);
    let free = fs2::available_space(dir)?;
    ensure!(free > need, "faltam {:.1} GB livres para copiar as gravações", (need - free) as f64 / 1e9);
    let mut failed = Vec::new();
    for (i, (name, path)) in list.iter().enumerate() {
        let target = dir.join(format!("{:02} - {name}", i + 1));
        let show = |done: u64, len: u64| on_progress(format!("Copiando os áudios usados · {} de {} · {}%", i + 1, list.len(), done * 100 / len.max(1)));
        let copied = match path {
            Ok(path) => copy_one(path, &target, cancel, show),
            Err(error) => Err(anyhow::anyhow!("{error}")),
        };
        if cancel.load(Ordering::Relaxed) {
            bail!("exportação cancelada pelo usuário");
        }
        if let Err(error) = copied {
            failed.push(format!("{name}: {error}"));
        }
    }
    Ok(failed)
}

fn copy_one(from: &Path, to: &Path, cancel: &AtomicBool, show: impl Fn(u64, u64)) -> Result<()> {
    let mut input = std::fs::File::open(from)?;
    let len = input.metadata()?.len();
    if std::fs::metadata(to).is_ok_and(|m| m.len() == len) {
        return Ok(());
    }
    let mut part = to.as_os_str().to_owned();
    part.push(".part");
    let part = PathBuf::from(part);
    let result = (|| -> Result<()> {
        let mut output = std::fs::File::create(&part)?;
        let mut block = vec![0u8; 4 << 20];
        let mut done = 0u64;
        let mut shown = std::time::Instant::now();
        show(0, len);
        loop {
            if cancel.load(Ordering::Relaxed) { bail!("cancelado"); }
            let n = input.read(&mut block)?;
            if n == 0 { break; }
            output.write_all(&block[..n])?;
            done += n as u64;
            if shown.elapsed().as_millis() >= 500 { show(done, len); shown = std::time::Instant::now(); }
        }
        ensure!(done == len, "a leitura terminou antes do fim");
        output.sync_all()?;
        drop(output);
        std::fs::rename(&part, to)?;
        Ok(())
    })();
    if result.is_err() { let _ = std::fs::remove_file(&part); }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_each_audible_recording_once_and_reports_the_missing_one() {
        let dir = crate::uniqueness::tests::tempfile_dir("usados");
        let vault = dir.join("acervo");
        // Mesmo nome em pastas diferentes, para as cópias não se atropelarem.
        for (i, file) in ["chuva/som.wav", "vento/som.wav", "mudo/calado.wav", "sumiu/sumiu.wav"].iter().enumerate() {
            let frames = vec![[0.1 * (i + 1) as f32; 2]; 48000 * 2];
            crate::render::write_standard_wav16(&vault.join(file), 48000, &frames, 1).unwrap();
        }
        let roots = [vault.to_string_lossy().into_owned()];
        let db = dir.join("catalog.sqlite");
        crate::catalog::scan_vault(&db, &roots, |_| {}).unwrap();
        let id = |category: &str| -> String { rusqlite::Connection::open(&db).unwrap()
            .query_row("SELECT clip_id FROM vfx_files WHERE category=?1", [category], |r| r.get(0)).unwrap() };
        let mut edl = crate::uniqueness::tests::make_edl("usados", &id("chuva"), 0.0, 60.0);
        edl.tracks.truncate(1);
        let base = edl.tracks[0].clone();
        let repeated = base.segments[0].clone();
        edl.tracks[0].segments.push(repeated);
        for (category, mute) in [("vento", false), ("mudo", true), ("sumiu", false)] {
            let mut track = base.clone();
            track.mute = Some(mute);
            for s in &mut track.segments { s.source_clip_id = id(category); }
            edl.tracks.push(track);
        }
        std::fs::remove_file(vault.join("sumiu/sumiu.wav")).unwrap();

        let out = dir.join("saida").join(FOLDER);
        let go = AtomicBool::new(false);
        let failed = copy(&edl, &db, &roots, &out, &go, |_| {}).unwrap();
        let names = || { let mut v: Vec<_> = std::fs::read_dir(&out).unwrap().flatten().map(|e| e.file_name().into_string().unwrap()).collect(); v.sort(); v };
        assert_eq!(names(), ["01 - som.wav", "02 - som.wav"]);
        assert_eq!(failed.len(), 1);
        assert!(failed[0].starts_with("sumiu.wav"), "{failed:?}");
        assert_eq!(std::fs::read(out.join("01 - som.wav")).unwrap(), std::fs::read(vault.join("chuva/som.wav")).unwrap());
        assert_eq!(std::fs::read(out.join("02 - som.wav")).unwrap(), std::fs::read(vault.join("vento/som.wav")).unwrap());
        assert_eq!(size(&edl, &db, &roots).0, 2);

        // Uma cópia cortada é refeita; cancelar para sem deixar sobra.
        std::fs::write(out.join("01 - som.wav"), b"cortado").unwrap();
        assert!(copy(&edl, &db, &roots, &out, &AtomicBool::new(true), |_| {}).is_err());
        assert_eq!(names(), ["01 - som.wav", "02 - som.wav"]);
        copy(&edl, &db, &roots, &out, &go, |_| {}).unwrap();
        assert_eq!(std::fs::read(out.join("01 - som.wav")).unwrap(), std::fs::read(vault.join("chuva/som.wav")).unwrap());
        // Nunca dentro do acervo; uma pasta vizinha de nome parecido pode.
        assert!(copy(&edl, &db, &roots, &vault.join("copias"), &go, |_| {}).is_err());
        assert!(copy(&edl, &db, &roots, &dir.join("acervo usado"), &go, |_| {}).is_ok());
        let _ = std::fs::remove_dir_all(dir);
    }
}
