use super::*;
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Reading {
    pub format: String,
    pub integrated_lufs: f64,
    pub true_peak_dbtp: f64,
}

// Mede a entrada do filtro, sem escrever nem normalizar a gravação entregue.
pub(super) fn measure(file: &ExportFile, cancel: &AtomicBool) -> Result<Reading> {
    // R128 analyzes the original signal without normalizing or resampling the entire
    // output to 192 kHz. Keep the previous meter for stripped FFmpeg builds.
    measure_with(file, cancel, true).or_else(|err| {
        if cancel.load(Ordering::Relaxed) {
            Err(err)
        } else {
            measure_with(file, cancel, false)
        }
    })
}

fn summary(log: &str) -> Option<(f64, f64)> {
    let (_, summary) = log.rsplit_once("Summary:")?;
    let value = |key: &str| {
        summary
            .lines()
            .find_map(|line| line.trim().strip_prefix(key))?
            .split_whitespace()
            .next()?
            .parse::<f64>()
            .ok()
            .filter(|n| n.is_finite())
    };
    Some((value("I:")?, value("Peak:")?))
}

fn measure_with(file: &ExportFile, cancel: &AtomicBool, fast: bool) -> Result<Reading> {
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
            if fast {
                "ebur128=peak=true:framelog=verbose"
            } else {
                "loudnorm=print_format=json"
            },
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
    if fast {
        let (integrated_lufs, true_peak_dbtp) = summary(&log).ok_or_else(fail)?;
        return Ok(Reading {
            format: file.format.clone(),
            integrated_lufs,
            true_peak_dbtp,
        });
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

#[test]
fn reads_final_integrated_and_true_peak_only() {
    assert_eq!(
        summary(
            "I: -90
Summary:
 I: -20.1 LUFS
 True peak:
 Peak: -1.4 dBFS"
        ),
        Some((-20.1, -1.4))
    );
    assert!(summary(
        "Summary:
 I: -20.1 LUFS
 Peak: -inf dBFS"
    )
    .is_none());
}
