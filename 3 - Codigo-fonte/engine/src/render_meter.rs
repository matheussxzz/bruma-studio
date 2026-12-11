use super::*;
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Reading {
    pub format: String,
    pub integrated_lufs: f64,
    pub true_peak_dbtp: f64,
}

// Mede a entrada do filtro, sem escrever nem normalizar a gravação entregue.
pub(super) fn measure(file: &ExportFile, cancel: &AtomicBool) -> Result<Reading> {
    use std::io::Read;
    let mut cmd = Command::new(
        util::find_ffmpeg().ok_or_else(|| anyhow!("FFmpeg ausente para medir a exportação"))?,
    );
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let mut child = cmd
        .args(["-nostdin", "-hide_banner", "-nostats", "-xerror", "-i"])
        .arg(&file.path)
        .args([
            "-map",
            "0:a:0",
            "-af",
            "loudnorm=print_format=json",
            "-f",
            "null",
            "-",
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()?;
    let mut pipe = child.stderr.take().unwrap();
    let reader = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        pipe.read_to_end(&mut bytes)?;
        Ok::<_, std::io::Error>(bytes)
    });
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if cancel.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            bail!("Medição cancelada. Arquivos já gravados.");
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    };
    let bytes = reader
        .join()
        .map_err(|_| anyhow!("Falha ao ler o medidor"))??;
    let log = String::from_utf8_lossy(&bytes);
    let fail = || anyhow!("Não foi possível medir o arquivo {}.", file.path);
    if !status.success() {
        return Err(fail());
    }
    let start = log.rfind('{').ok_or_else(fail)?;
    let end = log[start..].find('}').ok_or_else(fail)?;
    let json: serde_json::Value = serde_json::from_str(&log[start..=start + end])?;
    let read = |key: &str| {
        json[key]
            .as_str()
            .and_then(|v| v.parse::<f64>().ok())
            .filter(|x| x.is_finite())
            .ok_or_else(fail)
    };
    Ok(Reading {
        format: file.format.clone(),
        integrated_lufs: read("input_i")?,
        true_peak_dbtp: read("input_tp")?,
    })
}
