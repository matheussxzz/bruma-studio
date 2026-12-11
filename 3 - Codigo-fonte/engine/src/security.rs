//! Guardião de caminhos: a IA nunca envia paths; internamente todo arquivo do Cofre VFX
//! é resolvido a partir do catálogo e validado aqui (canonicalização NTFS, bloqueio de
//! traversal, ADS, nomes reservados e raízes não autorizadas).

use anyhow::{bail, Result};
use std::path::{Component, Path, PathBuf};

const RESERVED: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

fn lower(p: &Path) -> String {
    p.to_string_lossy().to_lowercase().replace('/', "\\")
}

pub fn starts_with_ci(child: &Path, root: &Path) -> bool {
    let c = lower(child);
    let r = lower(root);
    let r = r.trim_end_matches('\\');
    c == r || c.starts_with(&format!("{}\\", r))
}

/// Valida um caminho relativo vindo do catálogo.
pub fn check_relative(rel: &str) -> Result<()> {
    if rel.contains(':') {
        bail!("caminho bloqueado: Alternate Data Stream / drive em caminho relativo");
    }
    for comp in Path::new(rel).components() {
        match comp {
            Component::Normal(c) => {
                let s = c.to_string_lossy().to_ascii_uppercase();
                let stem = s.split('.').next().unwrap_or("");
                if RESERVED.contains(&stem) {
                    bail!("caminho bloqueado: nome reservado do Windows ({})", stem);
                }
            }
            Component::CurDir => {}
            _ => bail!("caminho bloqueado: traversal/absoluto em caminho relativo"),
        }
    }
    Ok(())
}

/// Resolve `root + rel` garantindo que o resultado canônico continua dentro de uma raiz autorizada.
pub fn resolve_vault_file(root: &str, rel: &str, allowed_roots: &[String]) -> Result<PathBuf> {
    check_relative(rel)?;
    let root_c = std::fs::canonicalize(root)?;
    let authorized = allowed_roots.iter().any(|a| {
        std::fs::canonicalize(a)
            .map(|ac| lower(&ac) == lower(&root_c))
            .unwrap_or(false)
    });
    if !authorized {
        bail!("raiz do acervo não autorizada nas configurações");
    }
    let full_c = std::fs::canonicalize(root_c.join(rel))?;
    if !starts_with_ci(&full_c, &root_c) {
        bail!("path traversal bloqueado (link/junction fora do cofre)");
    }
    Ok(full_c)
}

/// Impede que a pasta de saída fique dentro do cofre VFX (Zona A) — o cofre nunca recebe escrita.
pub fn check_output_dir(out: &Path, vault_roots: &[String]) -> Result<()> {
    let out_l = lower(out);
    for r in vault_roots {
        let rp = std::fs::canonicalize(r).unwrap_or_else(|_| PathBuf::from(r));
        let rl = lower(&rp).replace("\\\\?\\", "");
        let ol = out_l.replace("\\\\?\\", "");
        if ol.starts_with(rl.trim_end_matches('\\')) {
            bail!("a pasta de exportação não pode ficar dentro do acervo VFX (somente leitura)");
        }
    }
    Ok(())
}
