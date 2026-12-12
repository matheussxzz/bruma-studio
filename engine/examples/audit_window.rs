//! Compare pre/post limiter RMS at arbitrary points in an isolated project.
//! cargo run --release -p audion-engine --example audit_window -- <data-dir> <bundle> <time-in-seconds> ...
use audion_engine::{edl::Edl,mixer::ChunkedMixer,render::resolve_calibration_gain};
use std::{fs,path::PathBuf};
fn main()->anyhow::Result<()>{
 let mut args=std::env::args().skip(1);
 let data=PathBuf::from(args.next().expect("data directory"));
 let bundle=PathBuf::from(args.next().expect("bundle"));
 let edl:Edl=serde_json::from_slice(&fs::read(bundle.join("edl.json"))?)?;
 let settings:serde_json::Value=serde_json::from_slice(&fs::read(data.join("settings.json"))?)?;
 let roots:Vec<String>=serde_json::from_value(settings["vault_roots"].clone())?;
 let sr=edl.sample_rate as usize;
 let span=|buf:&[[f64;2]]|{
    let levels=buf.chunks_exact(sr).skip(1).map(|w|10.*(w.iter().map(|[l,r]|l*l+r*r).sum::<f64>()/(2*sr) as f64).log10());
    levels.clone().fold(-100.,f64::max)-levels.fold(0.,f64::min)
 };
 for n in args{
 let t=n.parse::<f64>()?;
 let mut mix=ChunkedMixer::new(&edl,&data.join("vault-cache/catalog.sqlite"),&roots,None)?;
 let gain=resolve_calibration_gain(&edl,&mut mix)?;
 let mut raw=mix.render_window_pre_limiter(&edl,t-6.,11.)?;
 for frame in &mut raw{for s in frame{*s*=gain;}}
 let before=span(&raw);
 if let Some(out)=std::env::var_os("BRUMA_QA_PCM"){
   let bytes:Vec<_>=raw.iter().flatten().flat_map(|s|s.to_le_bytes()).collect();
   fs::write(PathBuf::from(out).join(format!("pre_{t}.f64")),bytes)?;
 }
 ChunkedMixer::calibration_limiter(&edl).process(&mut raw);
 println!("{t} · antes {before:.3} dB · depois {:.3} dB",span(&raw));
 }
 Ok(())
}
