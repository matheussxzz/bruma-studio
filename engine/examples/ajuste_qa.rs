//! Mede volume e trovões de um projeto COPIADO: `ajuste_qa <Dados copiado> <acervo> <bundle> [pedido]`.
use audion_engine::{edl::Edl, mixer::ChunkedMixer, paths::AppPaths, project, render};
use std::path::{Path, PathBuf};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let p = AppPaths::resolve(Some(PathBuf::from(&a[1]))).unwrap();
    let roots = vec![a[2].clone()];
    let bundle = Path::new(&a[3]);
    if let Some(text) = a.get(4) {
        match project::apply_chat_instruction(&p, &roots, bundle, text) {
            Ok(m) => println!("{text}: {}", m.message),
            Err(e) => println!("{text}: ERRO {e}"),
        }
    }
    let e: Edl = serde_json::from_slice(&std::fs::read(bundle.join("edl.json")).unwrap()).unwrap();
    let mut mixer = ChunkedMixer::new(&e, &p.catalog_db, &roots, Some(&p.cache_dir)).unwrap().for_offline_render();
    let gain = render::estimate_calibration_gain(&e, &mut mixer).unwrap();
    let mut level = |from: f64, len: f64| {
        let mut meter = ebur128::EbuR128::new(2, e.sample_rate, ebur128::Mode::I | ebur128::Mode::TRUE_PEAK).unwrap();
        let mut at = from;
        while at < from + len {
            let sound: Vec<f32> = mixer.render_window(&e, at, (from + len - at).min(10.0), gain).unwrap().into_iter().flatten().collect();
            meter.add_frames_f32(&sound).unwrap();
            at += 10.0;
        }
        (meter.loudness_global().unwrap(), 20.0 * meter.true_peak(0).unwrap().max(meter.true_peak(1).unwrap()).log10())
    };
    let (lufs, peak) = level(0.0, (e.total_duration_sec as f64).min(600.0));
    println!("ganho {:.1} dB | {lufs:.1} LUFS (alvo {:.1}) | pico {peak:.1}", 20.0 * gain.log10(), e.target_lufs);
    for s in e.tracks.iter().filter(|t| t.id == "trk_thunder").flat_map(|t| &t.segments).take(6) {
        let len = s.timeline_end_sec - s.timeline_start_sec;
        println!("  trovao {:.0}s: {:.1} LUFS | 20 s antes: {:.1}", s.timeline_start_sec, level(s.timeline_start_sec, len).0, level((s.timeline_start_sec - 21.0).max(0.0), 20.0).0);
    }
}
